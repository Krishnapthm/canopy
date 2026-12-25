// Apple's on-device dictation (macOS 26 and later) behind a few C functions for src/voice/apple.rs.
// The Speech module has no Objective-C interface, so this is the app's only Swift. build.rs links
// it and the Swift runtime weakly: an older macOS starts the app and never calls into this file
// past the version check.

import AVFAudio
import Foundation
import Speech

/// What a callback reports. The same numbers are in src/voice/apple.rs.
private enum Kind {
    static let replace: Int32 = 0
    static let final: Int32 = 1
    static let ready: Int32 = 2
    static let done: Int32 = 3
    static let failed: Int32 = 4
    static let needsDownload: Int32 = 5
}

/// What the speech model of a language is up to. The same numbers are in src/voice/apple.rs.
private enum Status {
    static let unsupported: Int32 = 0
    static let needsDownload: Int32 = 1
    static let downloading: Int32 = 2
    static let ready: Int32 = 3
}

/// Reports to Rust: its context, a kind or status, a segment number and UTF-8 text.
public typealias Report = @convention(c) (UnsafeMutableRawPointer?, Int32, UInt32, UnsafePointer<CChar>) -> Void

private struct Target: @unchecked Sendable {
    let context: UnsafeMutableRawPointer?
    let report: Report
    func send(_ kind: Int32, _ segment: UInt32 = 0, _ text: String = "") { text.withCString { report(context, kind, segment, $0) } }
}

private struct Failure: Error { let text: String }

private func describe(_ error: Error) -> String { (error as? Failure)?.text ?? error.localizedDescription }

/// Live dictation in `language`, a code such as `en`, or the system's language when it is empty.
@available(macOS 26, *)
private func transcriber(_ language: String) async -> (DictationTranscriber, Locale)? {
    let wanted = language.isEmpty ? Locale.current : Locale(identifier: language)
    guard let locale = await DictationTranscriber.supportedLocale(equivalentTo: wanted) else { return nil }
    return (DictationTranscriber(locale: locale, contentHints: [], transcriptionOptions: [.punctuation],
                                 reportingOptions: [.volatileResults, .frequentFinalization], attributeOptions: []), locale)
}

/// macOS lets an app hold only a few languages: gives up the oldest when there is no room.
@available(macOS 26, *)
private func makeRoom(for locale: Locale) async {
    let held = await AssetInventory.reservedLocales
    if !held.contains(locale), held.count >= AssetInventory.maximumReservedLocales, let old = held.first {
        await AssetInventory.release(reservedLocale: old)
    }
}

/// What the speech model is up to. macOS calls a model that is already on this Mac (from the
/// keyboard's dictation or another app) not installed until this app reserves its language.
@available(macOS 26, *)
private func inventory(_ transcriber: DictationTranscriber, _ locale: Locale) async -> AssetInventory.Status {
    let status = await AssetInventory.status(forModules: [transcriber])
    guard status == .supported, await DictationTranscriber.installedLocales.contains(locale) else { return status }
    await makeRoom(for: locale)
    _ = try? await AssetInventory.reserve(locale: locale)
    return await AssetInventory.status(forModules: [transcriber])
}

@available(macOS 26, *)
private final class Dictation: @unchecked Sendable {
    private let audio: AsyncStream<Data>.Continuation
    private var task: Task<Void, Never>?

    init(language: String, hints: [String], target: Target) {
        let (heard, audio) = AsyncStream.makeStream(of: Data.self)
        self.audio = audio
        task = Task {
            do {
                try await Self.run(language, hints, heard, target)
                target.send(Kind.done)
            } catch {
                target.send(Kind.failed, 0, describe(error))
            }
        }
    }

    func push(_ pcm: Data) { audio.yield(pcm) }
    func finish() { audio.finish() }
    func cancel() { audio.finish(); task?.cancel() }

    private static func run(_ language: String, _ hints: [String], _ heard: AsyncStream<Data>, _ target: Target) async throws {
        guard let (transcriber, locale) = await transcriber(language) else { throw Failure(text: "Apple dictation does not support this language") }
        guard await inventory(transcriber, locale) == .installed else { return target.send(Kind.needsDownload) }
        guard let input = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 24_000, channels: 1, interleaved: true),
              let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [transcriber], considering: input),
              let converter = AVAudioConverter(from: input, to: format) else { throw Failure(text: "no audio format fits") }
        let context = AnalysisContext()
        context.contextualStrings = [.general: hints]
        let analyzer = SpeechAnalyzer(modules: [transcriber])
        try await analyzer.setContext(context)
        try await analyzer.prepareToAnalyze(in: format)

        // Guesses replace each other until a final result closes the segment.
        let words = Task {
            var segment: UInt32 = 0
            for try await result in transcriber.results {
                target.send(result.isFinal ? Kind.final : Kind.replace, segment, String(result.text.characters))
                if result.isFinal { segment += 1 }
            }
        }
        let (inputs, analyzed) = AsyncStream.makeStream(of: AnalyzerInput.self)
        do {
            try await analyzer.start(inputSequence: inputs)
            target.send(Kind.ready)
            for await pcm in heard {
                if let buffer = convert(pcm, input, format, converter) { analyzed.yield(AnalyzerInput(buffer: buffer)) }
            }
            analyzed.finish()
            try Task.checkCancellation()
            try await analyzer.finalizeAndFinishThroughEndOfInput()
            try await words.value
        } catch {
            analyzed.finish()
            await analyzer.cancelAndFinishNow()
            words.cancel()
            // Nothing may be reported after the failure: Rust frees the context then.
            _ = await words.result
            throw error
        }
    }

    /// The samples in the analyzer's format. The converter keeps its state between calls.
    private static func convert(_ pcm: Data, _ from: AVAudioFormat, _ to: AVAudioFormat, _ converter: AVAudioConverter) -> AVAudioPCMBuffer? {
        let frames = AVAudioFrameCount(pcm.count / 2)
        guard frames > 0, let source = AVAudioPCMBuffer(pcmFormat: from, frameCapacity: frames) else { return nil }
        source.frameLength = frames
        pcm.withUnsafeBytes { bytes in
            if let samples = source.int16ChannelData, let base = bytes.baseAddress { memcpy(samples[0], base, Int(frames) * 2) }
        }
        let room = AVAudioFrameCount(Double(frames) * to.sampleRate / from.sampleRate) + 64
        guard let out = AVAudioPCMBuffer(pcmFormat: to, frameCapacity: room) else { return nil }
        nonisolated(unsafe) var given = false
        var error: NSError?
        converter.convert(to: out, error: &error) { _, status in
            status.pointee = given ? .noDataNow : .haveData
            defer { given = true }
            return given ? nil : source
        }
        return error == nil && out.frameLength > 0 ? out : nil
    }
}

/// Reports once: the `Status` of the language's speech model.
@_cdecl("canopy_speech_status")
public func speechStatus(_ language: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?, _ report: @escaping Report) {
    let (language, target) = (String(cString: language), Target(context: context, report: report))
    guard #available(macOS 26, *) else { return target.send(Status.unsupported) }
    Task {
        guard let (transcriber, locale) = await transcriber(language) else { return target.send(Status.unsupported) }
        switch await inventory(transcriber, locale) {
        case .installed: target.send(Status.ready)
        case .downloading: target.send(Status.downloading)
        case .supported: target.send(Status.needsDownload)
        case .unsupported: target.send(Status.unsupported)
        @unknown default: target.send(Status.unsupported)
        }
    }
}

/// Has macOS download the language's speech model. Reports once: `done` or `failed`.
@_cdecl("canopy_speech_download")
public func speechDownload(_ language: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?, _ report: @escaping Report) {
    let (language, target) = (String(cString: language), Target(context: context, report: report))
    guard #available(macOS 26, *) else { return target.send(Kind.failed, 0, "Apple dictation needs macOS 26") }
    Task {
        do {
            guard let (transcriber, locale) = await transcriber(language) else { throw Failure(text: "Apple dictation does not support this language") }
            await makeRoom(for: locale)
            try await AssetInventory.assetInstallationRequest(supporting: [transcriber])?.downloadAndInstall()
            target.send(Kind.done)
        } catch {
            target.send(Kind.failed, 0, describe(error))
        }
    }
}

/// Starts dictating; `hints` are names, one per line. The last report is `done`, `failed` or
/// `needsDownload` followed by `done`. Null when macOS is too old, with nothing reported.
@_cdecl("canopy_speech_start")
public func speechStart(_ language: UnsafePointer<CChar>, _ hints: UnsafePointer<CChar>, _ context: UnsafeMutableRawPointer?, _ report: @escaping Report) -> UnsafeMutableRawPointer? {
    guard #available(macOS 26, *) else { return nil }
    let names = String(cString: hints).split(separator: "\n").map(String.init)
    return Unmanaged.passRetained(Dictation(language: String(cString: language), hints: names, target: Target(context: context, report: report))).toOpaque()
}

/// Mono 16-bit samples at 24 kHz.
@_cdecl("canopy_speech_push")
public func speechPush(_ dictation: UnsafeMutableRawPointer, _ pcm: UnsafePointer<UInt8>, _ count: Int) {
    guard #available(macOS 26, *) else { return }
    Unmanaged<Dictation>.fromOpaque(dictation).takeUnretainedValue().push(Data(bytes: pcm, count: count))
}

/// No more audio: the last words are still reported.
@_cdecl("canopy_speech_finish")
public func speechFinish(_ dictation: UnsafeMutableRawPointer) {
    guard #available(macOS 26, *) else { return }
    Unmanaged<Dictation>.fromOpaque(dictation).takeUnretainedValue().finish()
}

/// Ends it if it still runs, and frees it.
@_cdecl("canopy_speech_free")
public func speechFree(_ dictation: UnsafeMutableRawPointer) {
    guard #available(macOS 26, *) else { return }
    Unmanaged<Dictation>.fromOpaque(dictation).takeRetainedValue().cancel()
}
