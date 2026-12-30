"use client";
import { useEffect, useRef } from "react";
import { type SceneName, scenes } from "@/scenes";

/** A picture of the app drawn with the landing page's parts. It lives in a shadow root, so the app's styles and the
 *  page's never meet, and it is inert: nothing in it can be selected, copied, dragged or focused. */
export function Scene({ name, alt }: { name: SceneName; alt: string }) {
  const host = useRef<HTMLDivElement>(null);
  const [width, height] = scenes[name].size;
  useEffect(() => {
    const el = host.current!;
    const shadow = el.shadowRoot ?? el.attachShadow({ mode: "open" });
    let gone = false, stop = () => {};
    const styles = document.createElement("link");
    styles.rel = "stylesheet";
    styles.href = "/canopy/docs/scene.css";
    const stage = document.createElement("div");
    stage.dataset.theme = "dark";
    stage.style.cssText = `width:${width}px;height:${height}px;transform-origin:0 0;visibility:hidden`;
    const fit = new ResizeObserver(() => { stage.style.transform = `scale(${el.clientWidth / width})`; });
    fit.observe(el);
    const styled = new Promise((done) => { styles.onload = done; });
    shadow.replaceChildren(styles, stage);
    // The scene measures itself, so it starts once its styles and fonts are in.
    Promise.all([scenes[name].load(), styled, document.fonts.ready]).then(([scene]) => {
      if (gone) return;
      stop = scene.default(stage);
      stage.style.visibility = "";
    });
    return () => { gone = true; stop(); fit.disconnect(); };
  }, [name, width, height]);
  return <figure className={width > 1000 ? "shot wide" : "shot"}><div ref={host} className="scene" role="img" aria-label={alt} inert style={{ aspectRatio: `${width} / ${height}` }} /></figure>;
}
