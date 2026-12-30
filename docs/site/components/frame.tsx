"use client";
import { useEffect, useRef } from "react";
import { address, type FrameName, recipe } from "@/lib/frames";

/** A picture of the app: an approved design, running live at its own 1440x900 and seen through a crop. Nothing is an
 *  image, so it stays sharp at any zoom, and it is inert, so nothing in it can be clicked, selected or focused. */
export function Frame({ name, alt }: { name: FrameName; alt: string }) {
  const host = useRef<HTMLDivElement>(null);
  const [x, y, width, height] = recipe(name).crop;
  useEffect(() => {
    const el = host.current!, view = el.querySelector("iframe")!;
    const fit = new ResizeObserver(() => { view.style.transform = `scale(${el.clientWidth / width}) translate(${-x}px, ${-y}px)`; });
    fit.observe(el);
    view.onload = async () => {
      const [{ fillPanes }] = await Promise.all([import("@/lib/panes"), (view.contentWindow as Window & { ready?: Promise<void> }).ready]);
      if (!view.contentDocument) return; // the reader has left the page
      await fillPanes(view.contentDocument, recipe(name).panes);
      view.style.opacity = "1";
    };
    view.src = address(recipe(name));
    return () => { fit.disconnect(); view.onload = null; };
  }, [name, x, y, width]);
  return (
    <figure className="shot">
      <div ref={host} className="frame" role="img" aria-label={alt} inert style={{ aspectRatio: `${width} / ${height}` }}>
        <iframe title={alt} width={1440} height={900} loading="lazy" tabIndex={-1} />
      </div>
    </figure>
  );
}
