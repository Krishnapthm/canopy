"use client";
import { useCopyButton } from "fumadocs-ui/utils/use-copy-button";

const ASK = "Here is a page from the docs of Canopy, a Mac app for running coding agents on one canvas. Explain it to me in plain words, short and friendly, then ask what I want to know more about.";

/** Copies a ready question with the whole page under it, to paste into any AI. `url` is the page as Markdown. */
export function CopyPrompt({ url }: { url: string }) {
  const [copied, onClick] = useCopyButton(() => {
    const prompt = fetch(url).then(async (res) => {
      if (!res.ok) throw new Error(`could not load ${url}: ${res.status}`);
      return `${ASK}\n\n---\n\n${await res.text()}`;
    });
    // Safari only allows a copy that starts inside the click, so the text goes in as a promise.
    return navigator.clipboard.write([new ClipboardItem({ "text/plain": prompt })]);
  });
  return <button type="button" className="copy" aria-live="polite" onClick={onClick} title="Copy this page with a question, to paste into any AI">{copied ? "copied" : "copy prompt"}</button>;
}
