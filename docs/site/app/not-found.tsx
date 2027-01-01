import { DocsPage } from "fumadocs-ui/layouts/notebook/page";
import Link from "next/link";

export default function NotFound() {
  return <DocsPage breadcrumb={{ enabled: false }} footer={{ enabled: false }}><div className="doc"><h1>nothing here</h1><p className="quiet">this page moved or never existed.</p><p><Link className="link" href="/">back to the docs</Link> or <a className="link" href="/canopy/docs/llms.txt">the list of every page</a></p></div></DocsPage>;
}
