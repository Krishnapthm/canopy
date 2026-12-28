// Canopy's page script for browser panes (docs/site/content/browser.md), injected at document
// start after the bundled react-grab, whose own start is turned off. Annotate asks it what
// is under a point (hit, at) and for the element's source; react-grab starts only for that,
// with telemetry and its own toolbar off.
// Agent-facing data only: no source or HTML leaves the page beyond what Canopy cuts.
(() => {
  if (window.__canopy) return;
  // The shortest CSS path, from the element up, that matches only this element in its root.
  const selector = (el) => {
    const steps = [];
    for (let node = el; node && node.nodeType === 1; node = node.parentElement) {
      let step = node.id ? `#${CSS.escape(node.id)}` : node.localName;
      const parent = node.parentElement;
      if (!node.id && parent) {
        const same = [...parent.children].filter((c) => c.localName === node.localName);
        if (same.length > 1) step += `:nth-of-type(${same.indexOf(node) + 1})`;
      }
      steps.unshift(step);
      if (el.getRootNode().querySelectorAll(steps.join(" > ")).length === 1) break;
    }
    return steps.join(" > ");
  };

  // The element's opening tag; Canopy cuts it to 80 characters.
  const openTag = (el) => {
    const attrs = [...el.attributes].map((a) => (a.value ? ` ${a.name}="${a.value}"` : ` ${a.name}`)).join("");
    return `<${el.localName}${attrs.slice(0, 200)}>`;
  };

  let api = null;
  function grab() {
    if (!api) {
      // react-grab keeps its toolbar's state in localStorage; clear it so no old toolbar returns.
      try { localStorage.removeItem("react-grab-toolbar-state"); } catch {}
      api = globalThis.__REACT_GRAB_MODULE__.init({
        telemetry: false,
        toolbar: { enabled: false },
        getContent: async (elements) => (await Promise.all(elements.map(async (el) => {
          const url = el.ownerDocument.URL;
          const fallback = selector(el);
          const { file, line } = await source(el);
          return `@${url} ${file ? file + (line ? `:${line}` : "") : fallback}`;
        }))).join("\n"),
      });
    }
    return api;
  }

  async function source(el) {
    try {
      const where = await grab().getSource(el);
      if (where) return { component: where.componentName, file: where.filePath, line: where.lineNumber, column: where.columnNumber };
    } catch {}
    return {};
  }

  const cut = (value, limit) => [...value.slice(0, limit * 2)].slice(0, limit).join("");
  const text = (el, limit) => cut((el.innerText ?? el.textContent ?? "").replace(/\s+/g, " ").trim(), limit);
  const rect = ({ x, y, width, height }) => [x, y, width, height];
  const caret = (x, y) => document.caretRangeFromPoint(x, y);
  const styleNames = ["display", "position", "width", "height", "margin", "padding", "font-size", "font-weight", "text-align", "color", "background-color"];
  const useful = "img, svg, picture, video, canvas, a, button, input, select, textarea, label, [role=button]";

  // The element a click at (x, y) means: an svg as a whole, and a bare wrapper div or span gives way to its parent.
  function target(x, y) {
    let el = document.elementFromPoint(x, y);
    if (!el) return null;
    el = el.closest("svg") ?? el;
    while (el.parentElement && el.matches("div, span") && !el.matches(useful)
      && el.childElementCount === 1
      && ![...el.childNodes].some(n => n.nodeType === Node.TEXT_NODE && n.textContent.trim())) {
      el = el.parentElement;
    }
    return el;
  }

  // The user's comments, drawn in the page so they scroll with it. `list` holds each one's number,
  // text, place in the document and the element it is on. Their text is only ever set as text.
  let list = [], pins = [], host = null, at = "", frame = 0, moved = -Infinity;
  const here = () => location.href.split("#")[0];
  const clipped = (el, x, y) => {
    for (let n = el.parentElement; n && n !== document.body && n !== document.documentElement; n = n.parentElement) {
      const style = getComputedStyle(n);
      if (style.overflowX === "visible" && style.overflowY === "visible") continue;
      const box = n.getBoundingClientRect();
      if (x < box.left || x > box.right || y < box.top || y > box.bottom) return true;
    }
    return false;
  };
  // Where a comment is in the viewport now, or null while its element is hidden. One whose element
  // is gone keeps its place in the document.
  const place = (comment) => {
    const [x, y, w, h] = comment.rect;
    let el = null;
    try { el = comment.selector ? document.querySelector(comment.selector) : null; } catch {}
    if (!el) return [x - scrollX, y - scrollY, w, h];
    const box = el.getBoundingClientRect();
    if (!box.width && !box.height) return null;
    const now = comment.offset ? [box.x + comment.offset[0], box.y + comment.offset[1], w, h] : rect(box);
    return clipped(el, now[0] + 1, now[1] + 1) ? null : now;
  };
  const draw = () => {
    frame = 0;
    if (!host) return;
    const base = host.getBoundingClientRect();
    list.forEach((comment, i) => {
      const now = here() === at ? place(comment) : null;
      pins[i].style.display = now ? "" : "none";
      if (!now) return;
      pins[i].style.transform = `translate(${Math.max(now[0] - base.x, 10)}px, ${Math.max(now[1] - base.y, 10)}px)`;
      pins[i].classList.toggle("left", now[0] > innerWidth / 2);
    });
  };
  const redraw = () => { if (host && !frame) frame = requestAnimationFrame(draw); };
  const resized = new ResizeObserver(redraw);
  const pinStyle = `
    .pin { position: absolute; width: 0; height: 0; font: 12px/18px -apple-system, system-ui, sans-serif; }
    .pin:hover { z-index: 1; }
    .dot { position: absolute; left: -10px; top: -10px; width: 20px; height: 20px; border-radius: 50%; pointer-events: auto; cursor: default;
      background: #2563eb; color: #fff; font-size: 11px; font-weight: 600; line-height: 20px; text-align: center; box-shadow: 0 0 0 2px #fff; }
    .area { position: absolute; box-sizing: border-box; border: 1px solid #2563eb; background: #2563eb1f; }
    .note { position: absolute; left: 16px; top: -12px; box-sizing: border-box; width: max-content; max-width: 240px; padding: 3px 8px; border-radius: 6px;
      background: #fff; color: #18181b; box-shadow: 0 0 0 1px #0000001f, 0 2px 8px #00000029; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .left .note { left: auto; right: 16px; }
    .pin:hover .note { white-space: pre-wrap; overflow-wrap: anywhere; }`;
  const part = (name, parent, content) => {
    const el = document.createElement("div");
    el.className = name;
    if (content !== undefined) el.textContent = content;
    parent.append(el);
    return el;
  };
  const touched = () => { moved = performance.now(); };
  const still = () => performance.now() - moved >= 150;
  addEventListener("scroll", () => { touched(); redraw(); }, { capture: true, passive: true });
  addEventListener("wheel", touched, { capture: true, passive: true });
  addEventListener("resize", redraw, { passive: true });

  window.__canopy = {
    // Draws these comments in place of the ones before.
    pins(comments) {
      host?.remove();
      resized.disconnect();
      [list, pins, host, at] = [comments, [], null, here()];
      if (!comments.length) return;
      host = document.createElement("div");
      host.style.cssText = "all: initial !important; position: absolute !important; left: 0 !important; top: 0 !important; width: 0 !important; height: 0 !important; z-index: 2147483647 !important; pointer-events: none !important;";
      const root = host.attachShadow({ mode: "closed" });
      // A page's content policy can refuse a style element, but not a constructed sheet.
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(pinStyle);
      root.adoptedStyleSheets = [sheet];
      pins = comments.map((comment) => {
        const pin = part("pin", root);
        if (comment.area) Object.assign(part("area", pin).style, { width: `${comment.rect[2]}px`, height: `${comment.rect[3]}px` });
        part("dot", pin, String(comment.number));
        part("note", pin, comment.text);
        return pin;
      });
      document.documentElement.append(host);
      resized.observe(document.documentElement);
      if (document.body) resized.observe(document.body);
      draw();
    },
    // Takes the comments out of an agent's screenshot, and puts them back.
    veil(on) { host?.style.setProperty("display", on ? "none" : "block", "important"); },
    // The page's scroll and where these comments are in the viewport.
    places: (comments) => ({ scroll: [scrollX, scrollY], places: comments.map(place), still: still() }),
    // Waits out a scroll, up to half a second a call. Whether the page is still.
    async settled() {
      for (let i = 0; i < 10 && !still(); i++) await new Promise((done) => setTimeout(done, 50));
      return still();
    },
    // Scrolls what is under the point, as a wheel over it would.
    wheel(dx, dy, x, y) {
      touched();
      for (let n = document.elementFromPoint(x, y); n && n !== document.body && n !== document.documentElement; n = n.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(n);
        const [left, top] = [n.scrollLeft, n.scrollTop];
        if (/auto|scroll/.test(overflowX + overflowY)) n.scrollBy({ left: dx, top: dy, behavior: "instant" });
        if (n.scrollLeft !== left || n.scrollTop !== top) return;
      }
      window.scrollBy({ left: dx, top: dy, behavior: "instant" });
    },
    // The element an area belongs to, and where in it the area starts.
    within(x, y, w, h) {
      let el = target(x + w / 2, y + h / 2);
      const holds = (box) => box.left <= x && box.top <= y && box.right >= x + w && box.bottom >= y + h;
      while (el?.parentElement && !holds(el.getBoundingClientRect())) el = el.parentElement;
      if (!el) return null;
      const box = el.getBoundingClientRect();
      return { selector: selector(el), offset: [x - box.x, y - box.y] };
    },
    // The box and short name Annotate draws while the pointer moves over the still.
    hit(x, y) {
      const el = target(x, y);
      if (!el) return null;
      const id = el.id ? `#${CSS.escape(el.id)}` : "";
      const cls = !id && typeof el.className === "string" && el.className.trim() ? `.${CSS.escape(el.className.trim().split(/\s+/)[0])}` : "";
      return { rect: rect(el.getBoundingClientRect()), label: cut(`${el.localName}${id}${cls}`, 60) };
    },
    async at(x, y) {
      const el = target(x, y);
      if (!el) return null;
      const style = getComputedStyle(el);
      return {
        url: el.ownerDocument.URL, selector: selector(el), tag: cut(openTag(el), 80), text: text(el, 120),
        html: cut(el.outerHTML, 300), rect: rect(el.getBoundingClientRect()),
        styles: Object.fromEntries(styleNames.map(name => [name, style.getPropertyValue(name)])),
        ...await source(el),
      };
    },
    isText(x, y) {
      const range = caret(x, y);
      if (!range || range.startContainer.nodeType !== Node.TEXT_NODE) return false;
      range.selectNodeContents(range.startContainer);
      return [...range.getClientRects()].some(r => x >= r.left && x < r.right && y >= r.top && y < r.bottom);
    },
    textAt(x1, y1, x2, y2) {
      const a = caret(x1, y1);
      const b = caret(x2, y2);
      if (!a || !b) return null;
      const [start, end] = a.compareBoundaryPoints(Range.START_TO_START, b) <= 0 ? [a, b] : [b, a];
      const range = document.createRange();
      range.setStart(start.startContainer, start.startOffset);
      range.setEnd(end.startContainer, end.startOffset);
      const common = range.commonAncestorContainer;
      const el = common.nodeType === Node.ELEMENT_NODE ? common : common.parentElement;
      const selected = cut(range.toString(), 300);
      if (!selected || !el) return null;
      const [box, all] = [el.getBoundingClientRect(), range.getBoundingClientRect()];
      return { text: selected, selector: selector(el), rects: [...range.getClientRects()].map(rect),
        within: { selector: selector(el), offset: [all.x - box.x, all.y - box.y] } };
    },
    size: () => [innerWidth, innerHeight],
  };
})();
