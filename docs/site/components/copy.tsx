"use client";
import { useState } from "react";

export function Copy() {
  const [done, setDone] = useState(false);
  return (
    <button type="button" className="copy" onClick={async (e) => {
      await navigator.clipboard.writeText(e.currentTarget.parentElement?.querySelector("pre")?.textContent?.trimEnd() ?? "");
      setDone(true);
      setTimeout(() => setDone(false), 1500);
    }}>{done ? "copied" : "copy"}</button>
  );
}
