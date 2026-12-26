import { anchor, fold, longDate, type Release } from "@/lib/changelog";
import { Code } from "./markdown";

// CHANGELOG.md is lowercase already and its capitals are names the app draws (Files, Settings), so only canopy changes.
const cased = (text: string) => text.replaceAll("Canopy", "canopy");
/** An item's text, with its `code` drawn as the other pages draw it. */
const Item = ({ text }: { text: string }) => <li>{text.split(/`([^`]+)`/).map((part, i) => (i % 2 ? <Code key={i}>{part}</Code> : cased(part)))}</li>;
const List = ({ items }: { items: string[] }) => <ul>{items.map((item) => <Item key={item} text={item} />)}</ul>;

/** The changelog page: a row per release, its version and date beside what changed. */
export function Changelog({ intro, releases }: { intro: string; releases: Release[] }) {
  return (
    <>
      <p>{cased(intro)}</p>
      {releases.map((release) => (
        <section key={release.version} className="release">
          <div className="when">
            <h2 id={anchor(release.version)}><a href={`#${anchor(release.version)}`}>{release.version}</a></h2>
            <p className="quiet">{longDate(release.date)}</p>
          </div>
          <div>
            {release.groups.map((group) => {
              const { first, rest } = fold(group.items);
              return (
                <div key={group.name} className="group">
                  <p><strong>{group.name}</strong></p>
                  <List items={first} />
                  {rest.length > 0 && <details><summary>show {rest.length} more</summary><List items={rest} /></details>}
                </div>
              );
            })}
          </div>
        </section>
      ))}
    </>
  );
}
