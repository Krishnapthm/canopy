"use client";
import Link from "next/link";
import type { ComponentProps } from "react";

/** The header as two links, the mark to the landing page and "docs" to the docs home. Fumadocs passes the props of one title link; its `href` is dropped, since a link cannot hold another. */
export const Title = ({ href: _, ...props }: ComponentProps<"a">) => (
  <span {...props}>
    <a className="flex" href="https://krishnapthm.github.io/canopy/" aria-label="Canopy home page"><Mark /></a>
    <Link href="/">docs</Link>
  </span>
);

const Mark = () => (
  <svg className="mark" width="20" height="20" viewBox="32 51 411 416" aria-hidden="true">
    <path d="M32 202.728L106.889 304.707V466.061L36.413 382.211Z"/>
    <path d="M246.5 51.9998L245.5 56.9998L106.74 300.175L33.5977 201.891Z"/>
    <path d="M246.628 56.9999L254.651 57.4444L279.994 338.878L108.353 301.701Z"/>
    <path d="M256.5 56.9998L258.999 50.9999L442.853 252.034L283.454 339.324Z"/>
    <path d="M109.895 305.281L280.798 342.623L272.205 466.635H109.895Z"/>
    <path d="M285.48 342.762L442.404 257.117L424.752 360.456L276.716 466.061Z"/>
    <path d="M247.5 52.0002L258.041 51.3596L255 56.5002L246.5 56.0002Z"/>
  </svg>
);

/** GitHub's own mark. */
export const GitHub = () => <svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor" aria-hidden="true"><path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" /></svg>;
