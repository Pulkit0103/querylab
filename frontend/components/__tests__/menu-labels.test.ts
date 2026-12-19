import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

/**
 * Base UI throws (error #31, "MenuGroupContext is missing") when a menu label
 * is rendered outside a group, which crashes the page the moment the menu
 * opens. Checks every component statically.
 */
const root = join(__dirname, "..", "..");

function tsxFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (name === "node_modules" || name === "__tests__" || name.startsWith(".")) return [];
    if (statSync(path).isDirectory()) return tsxFiles(path);
    return name.endsWith(".tsx") ? [path] : [];
  });
}

/** Labels outside `<DropdownMenuGroup>`/`<DropdownMenuRadioGroup>`, by line. */
export function ungroupedLabels(source: string): number[] {
  const tag = /<(\/?)(DropdownMenuGroup|DropdownMenuRadioGroup|DropdownMenuLabel)\b[^>]*?(\/?)>/g;
  let depth = 0;
  const bad: number[] = [];
  for (const m of source.matchAll(tag)) {
    const [, closing, name, selfClosing] = m;
    if (name === "DropdownMenuLabel") {
      if (!closing && depth === 0) bad.push(source.slice(0, m.index).split("\n").length);
    } else if (closing) {
      depth -= 1;
    } else if (!selfClosing) {
      depth += 1;
    }
  }
  return bad;
}

describe("menu labels", () => {
  it("detects an ungrouped label", () => {
    expect(ungroupedLabels("<DropdownMenuContent>\n<DropdownMenuLabel>x</DropdownMenuLabel>")).toEqual([2]);
    expect(ungroupedLabels("<DropdownMenuGroup><DropdownMenuLabel>x</DropdownMenuLabel></DropdownMenuGroup>")).toEqual([]);
  });

  it("are always inside a menu group", () => {
    const offenders = ["app", "components"]
      .flatMap((d) => tsxFiles(join(root, d)))
      .flatMap((file) => ungroupedLabels(readFileSync(file, "utf8")).map((line) => `${relative(root, file)}:${line}`));
    expect(offenders).toEqual([]);
  });
});
