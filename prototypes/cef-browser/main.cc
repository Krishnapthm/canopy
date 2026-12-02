// Local windowless browser helper. Stdout carries little-endian BGRA frames; stdin carries
// one line per input event. Only the local prototype fixture origin may load.
#include "include/cef_app.h"
#include "include/cef_client.h"
#include "include/cef_parser.h"
#include "include/cef_task.h"
#include "include/base/cef_bind.h"
#include "include/base/cef_callback.h"
#include "include/wrapper/cef_closure_task.h"

#include <array>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <filesystem>
#include <poll.h>
#include <sstream>
#include <string>
#include <thread>
#include <unistd.h>
#include <utility>

namespace {
constexpr int kMaxSide = 2048;

struct Scratch {
  std::string path = (std::filesystem::temp_directory_path() / "canopy-cef-XXXXXX").string();
  bool created = mkdtemp(path.data()) != nullptr;
  ~Scratch() {
    if (!created) return;
    std::error_code error;
    std::filesystem::remove_all(path, error);
  }
};

bool FixtureUrl(const CefString& url) {
  CefURLParts parts;
  return CefParseURL(url, parts) &&
         CefString(&parts.scheme) == "http" &&
         CefString(&parts.host) == "127.0.0.1" &&
         CefString(&parts.port) == "8765" &&
         CefString(&parts.username).empty() && CefString(&parts.password).empty();
}

bool Send(unsigned type, unsigned width, unsigned height, const void* data, size_t length) {
  std::array<unsigned char, 9> header{static_cast<unsigned char>(type)};
  for (int byte = 0; byte < 4; ++byte) {
    header[1 + byte] = (width >> (8 * byte)) & 255;
    header[5 + byte] = (height >> (8 * byte)) & 255;
  }
  return fwrite(header.data(), 1, header.size(), stdout) == header.size() &&
         fwrite(data, 1, length, stdout) == length && fflush(stdout) == 0;
}

class Client final : public CefClient,
                     public CefRenderHandler,
                     public CefLifeSpanHandler,
                     public CefDownloadHandler,
                     public CefRequestHandler,
                     public CefResourceRequestHandler,
                     public CefLoadHandler {
 public:
  CefRefPtr<CefRenderHandler> GetRenderHandler() override { return this; }
  CefRefPtr<CefLifeSpanHandler> GetLifeSpanHandler() override { return this; }
  CefRefPtr<CefDownloadHandler> GetDownloadHandler() override { return this; }
  CefRefPtr<CefRequestHandler> GetRequestHandler() override { return this; }
  CefRefPtr<CefLoadHandler> GetLoadHandler() override { return this; }

  void GetViewRect(CefRefPtr<CefBrowser>, CefRect& rect) override {
    rect = CefRect(0, 0, width_, height_);
  }

  // The view rect is logical; CEF paints at this scale so HiDPI stays sharp.
  bool GetScreenInfo(CefRefPtr<CefBrowser>, CefScreenInfo& info) override {
    info.device_scale_factor = scale_;
    return true;
  }

  void OnPaint(CefRefPtr<CefBrowser>, PaintElementType type, const RectList&,
               const void* pixels, int width, int height) override {
    if (type == PET_VIEW && width > 0 && height > 0 && width <= kMaxSide && height <= kMaxSide)
      Send('F', width, height, pixels, size_t(width) * height * 4);
  }

  void OnAfterCreated(CefRefPtr<CefBrowser> browser) override { browser_ = browser; }
  void OnBeforeClose(CefRefPtr<CefBrowser>) override {
    browser_ = nullptr;
    CefQuitMessageLoop();
  }

  bool OnBeforePopup(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, int,
                     const CefString&, const CefString&, WindowOpenDisposition, bool,
                     const CefPopupFeatures&, CefWindowInfo&, CefRefPtr<CefClient>&,
                     CefBrowserSettings&, CefRefPtr<CefDictionaryValue>&, bool*) override {
    return true;
  }

  bool OnBeforeBrowse(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>,
                      CefRefPtr<CefRequest> request, bool, bool) override {
    return !FixtureUrl(request->GetURL()) && request->GetURL() != "about:blank";
  }

  bool CanDownload(CefRefPtr<CefBrowser>, const CefString&, const CefString&) override {
    return false;
  }

  CefRefPtr<CefResourceRequestHandler> GetResourceRequestHandler(
      CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>, CefRefPtr<CefRequest>,
      bool, bool, const CefString&, bool&) override { return this; }

  cef_return_value_t OnBeforeResourceLoad(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame>,
                                         CefRefPtr<CefRequest> request,
                                         CefRefPtr<CefCallback>) override {
    return FixtureUrl(request->GetURL()) ? RV_CONTINUE : RV_CANCEL;
  }

  void OnLoadError(CefRefPtr<CefBrowser>, CefRefPtr<CefFrame> frame, ErrorCode code,
                   const CefString& error, const CefString&) override {
    if (!frame->IsMain() || code == ERR_ABORTED) return;
    const std::string text = error.ToString();
    Send('E', text.size(), 0, text.data(), text.size());
  }

  void Input(std::string line) {
    if (!browser_) return;
    auto host = browser_->GetHost();
    std::istringstream input(line);
    char kind;
    if (!(input >> kind)) return;
    if (kind == 'Q') host->CloseBrowser(true);
    if (kind == 'N') {
      std::string url;
      if (input >> url && FixtureUrl(url)) browser_->GetMainFrame()->LoadURL(url);
    }
    if (kind == 'B') browser_->GoBack();
    if (kind == 'G') browser_->GoForward();
    if (kind == 'R') browser_->Reload();
    if (kind == 'S') {
      int w, h;
      float scale;
      if (input >> w >> h >> scale && w > 0 && h > 0 && scale >= 1 &&
          w * scale <= kMaxSide && h * scale <= kMaxSide &&
          (w != width_ || h != height_ || scale != scale_)) {
        bool rescaled = scale != scale_;
        width_ = w;
        height_ = h;
        scale_ = scale;
        if (rescaled) host->NotifyScreenInfoChanged();
        host->WasResized();
      }
    }
    if (kind == 'A') {
      bool focused;
      if (input >> focused) host->SetFocus(focused);
    }
    if (kind == 'K') {
      unsigned key, mods, character;
      if (input >> key >> mods >> character) {
        CefKeyEvent event;
        event.windows_key_code = key;
        event.modifiers = mods;
        if (key) {
          event.type = KEYEVENT_RAWKEYDOWN;
          host->SendKeyEvent(event);
        }
        if (character) {
          event.type = KEYEVENT_CHAR;
          event.windows_key_code = character;
          event.character = character;
          event.unmodified_character = character;
          host->SendKeyEvent(event);
        }
      }
    }
    if (kind == 'U') {
      CefKeyEvent event;
      if (input >> event.windows_key_code >> event.modifiers && event.windows_key_code) {
        event.type = KEYEVENT_KEYUP;
        host->SendKeyEvent(event);
      }
    }
    if (kind == 'D' || kind == 'M' || kind == 'W') {
      CefMouseEvent mouse;
      if (!(input >> mouse.x >> mouse.y >> mouse.modifiers)) return;
      if (kind == 'M') host->SendMouseMoveEvent(mouse, false);
      if (kind == 'D') {
        bool up;
        int clicks;
        if (input >> up >> clicks) host->SendMouseClickEvent(mouse, MBT_LEFT, up, clicks);
      }
      if (kind == 'W') {
        int dx, dy;
        if (input >> dx >> dy) host->SendMouseWheelEvent(mouse, dx, dy);
      }
    }
  }

 private:
  CefRefPtr<CefBrowser> browser_;
  int width_ = 1;
  int height_ = 1;
  float scale_ = 1;
  IMPLEMENT_REFCOUNTING(Client);
};

class App final : public CefApp, public CefBrowserProcessHandler {
 public:
  CefRefPtr<CefBrowserProcessHandler> GetBrowserProcessHandler() override { return this; }

  void OnBeforeCommandLineProcessing(const CefString& type, CefRefPtr<CefCommandLine> cmd) override {
    if (!type.empty()) return;
    for (const char* flag : {"disable-background-networking", "disable-component-update",
                            "disable-domain-reliability", "disable-sync", "no-first-run"})
      cmd->AppendSwitch(flag);
  }

  void OnContextInitialized() override {
    CefWindowInfo info;
    info.SetAsWindowless(0);
    CefBrowserSettings settings;
    settings.windowless_frame_rate = 30;
    settings.background_color = CefColorSetARGB(255, 255, 255, 255);
    client_ = new Client;
    // Create synchronously on the UI thread before any stdin commands are dispatched.
    if (!CefBrowserHost::CreateBrowserSync(info, client_, "about:blank", settings, nullptr, nullptr))
      CefQuitMessageLoop();
  }

  CefRefPtr<Client> client() const { return client_; }

 private:
  CefRefPtr<Client> client_;
  IMPLEMENT_REFCOUNTING(App);
};
}  // namespace

int main(int argc, char** argv) {
  CefMainArgs args(argc, argv);
  CefRefPtr<App> app = new App;
  const int subprocess = CefExecuteProcess(args, app, nullptr);
  if (subprocess >= 0) return subprocess;
  std::signal(SIGPIPE, SIG_IGN);
  Scratch scratch;
  if (!scratch.created) return 1;
  CefSettings settings;
  CefString(&settings.root_cache_path) = scratch.path;
  settings.windowless_rendering_enabled = true;
  settings.command_line_args_disabled = true;
  settings.log_severity = LOGSEVERITY_DISABLE;
  int stop[2];
  if (pipe(stop) != 0) return 1;
  if (fcntl(stop[0], F_SETFD, FD_CLOEXEC) < 0 || fcntl(stop[1], F_SETFD, FD_CLOEXEC) < 0)
    return 1;
  if (!CefInitialize(args, settings, app, nullptr)) return CefGetExitCode();
  std::thread input([app, read_end = stop[0]] {
    const auto post = [app](std::string line) {
      CefPostTask(TID_UI, base::BindOnce(
          [](CefRefPtr<App> app, std::string line) {
            if (auto client = app->client()) client->Input(std::move(line));
          }, app, std::move(line)));
    };
    pollfd fds[] = {{STDIN_FILENO, POLLIN, 0}, {read_end, POLLIN, 0}};
    std::string pending;
    char bytes[4096];
    while (poll(fds, 2, -1) > 0 && !fds[1].revents) {
      const auto len = read(STDIN_FILENO, bytes, sizeof(bytes));
      if (len <= 0) break;
      pending.append(bytes, len);
      for (size_t end; (end = pending.find('\n')) != std::string::npos;) {
        post(pending.substr(0, end));
        pending.erase(0, end + 1);
      }
    }
    if (!fds[1].revents) post("Q");
  });
  CefRunMessageLoop();
  close(stop[1]);
  input.join();
  close(stop[0]);
  CefShutdown();
}
