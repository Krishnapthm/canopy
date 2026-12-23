import { DocsPage } from "fumadocs-ui/layouts/docs/page";
import Link from "next/link";

export default function NotFound() {
  return <DocsPage breadcrumb={{ enabled: false }} footer={{ enabled: false }}><article className="doc"><h1>nothing here</h1><p className="quiet">This page moved or never existed.</p><p><Link className="link" href="/">Back to the docs</Link></p></article></DocsPage>;
}
