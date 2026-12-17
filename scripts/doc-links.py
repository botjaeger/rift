#!/usr/bin/env python3
"""Every relative link in the repo's Markdown: the file exists, and so does the heading
its #anchor names (GitHub's slugs). Vendored crates' upstream docs are left out.

`--self-test` runs the check on a page with a dead file, a dead anchor and good links.
"""

import pathlib
import re
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
LINK = re.compile(r"\]\(([^)\s]+)\)")
SKIP = re.compile(r"^(https?:|mailto:|(\.\./)+(releases|issues|pulls|actions|wiki)(/|$))")


def prose(text):
    """The lines outside fenced code blocks."""
    fence = False
    for n, line in enumerate(text.splitlines(), 1):
        if re.match(r"\s*(```|~~~)", line):
            fence = not fence
        elif not fence:
            yield n, line


def anchors(path):
    seen, out = {}, set()
    for _, line in prose(path.read_text()):
        if m := re.match(r"#{1,6} +(.*)", line):
            text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", m[1]).strip().lower()
            slug = re.sub(r"[^\w\- ]", "", text).replace(" ", "-")
            n = seen.get(slug, 0)
            seen[slug] = n + 1
            out.add(f"{slug}-{n}" if n else slug)
        out.update(re.findall(r'(?:id|name)="([^"]+)"', line))
    return out


def check(root, files):
    errors, count, cache = [], 0, {}
    for md in files:
        for n, line in prose(md.read_text()):
            for link in LINK.findall(re.sub(r"`[^`]*`", "", line)):
                if SKIP.match(link):
                    continue
                count += 1
                name, _, anchor = link.partition("#")
                target = md.parent / name.replace("%20", " ") if name else md
                where = f"{md.relative_to(root)}:{n}"
                if not target.exists():
                    errors.append(f"{where}: no such file ({link})")
                elif anchor and target.suffix == ".md":
                    key = target.resolve()
                    cache.setdefault(key, anchors(target))
                    if anchor not in cache[key]:
                        errors.append(f"{where}: no such heading ({link})")
    return errors, count


def self_test():
    with tempfile.TemporaryDirectory() as d:
        d = pathlib.Path(d)
        (d / "b.md").write_text("# B\n## Links (`x://`)\n```\n## not one\n```\n")
        (d / "a.md").write_text(
            "# A\n[ok](b.md#links-x) [ok](#a) [web](https://x.y)\n"
            "[file](gone.md) [head](b.md#not-one)\n```\n[code](gone.md)\n```\n")
        errors, count = check(d, [d / "a.md"])
        assert count == 4 and len(errors) == 2, (count, errors)
    print("doc-links: self-test passed")


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        self_test()
        sys.exit()
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md", ":!vendor/*/*"],
        cwd=ROOT, check=True, capture_output=True, text=True).stdout.split("\0")
    errors, count = check(ROOT, [ROOT / f for f in listed if f and (ROOT / f).exists()])
    print("\n".join(errors) if errors else f"doc-links: {count} links resolve")
    sys.exit(bool(errors))
