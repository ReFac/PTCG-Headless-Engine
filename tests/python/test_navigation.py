"""Keep both editions of the guides, source links and set directory navigable."""
from io import BytesIO
from pathlib import Path
import re
from unittest import TestCase
from urllib.parse import unquote, urlsplit
from zipfile import ZipFile

from scripts.package_windows import BUNDLE, add_guides

ROOT = Path(__file__).resolve().parents[2]
PAGES = [
    *ROOT.glob("README*.md"),
    *(ROOT / "data/sets").glob("README*.md"),
    *(ROOT / "docs").rglob("*.md"),
    *(ROOT / "reports").rglob("*.md"),
]
CHINESE = ".zh-CN.md"


def translation(page):
    if page.name.endswith(CHINESE):
        return page.with_name(page.name.removesuffix(CHINESE) + ".md")
    return page.with_suffix(CHINESE)


def local_links(body):
    for link in re.findall(r"\]\(([^\s)]+)\)", body):
        url = urlsplit(link)
        if not url.scheme and not url.netloc:
            yield unquote(url.path), unquote(url.fragment)


class NavigationTests(TestCase):
    def test_repository_links_resolve(self):
        for page in PAGES:
            body = page.read_text(encoding="utf8")
            with self.subTest(page=page.relative_to(ROOT)):
                self.assertIn(translation(page), PAGES)
                self.assertIn(f"]({translation(page).name})", body.splitlines()[2])
            for path, fragment in local_links(body):
                with self.subTest(page=page.relative_to(ROOT), path=path, fragment=fragment):
                    target = (page.parent / path).resolve() if path else page
                    self.assertTrue(target.is_relative_to(ROOT) and target.exists(), path)
                    if target.suffix == ".md" and target != translation(page):
                        self.assertEqual(page.name.endswith(CHINESE), target.name.endswith(CHINESE))
                    if fragment and target.suffix == ".md":
                        headings = re.findall(r"^#+ (.+)$", target.read_text(encoding="utf8"), re.M)
                        anchors = {re.sub(r"[^\w -]", "", h.lower()).replace(" ", "-") for h in headings}
                        self.assertIn(fragment, anchors)

    def test_guide_links_to_each_topic(self):
        docs = ROOT / "docs"
        for suffix in (".md", CHINESE):
            index = docs / ("README" + suffix)
            guide = index.read_text(encoding="utf8")
            for topic in docs.rglob("*.md"):
                if topic != index and topic.name.endswith(CHINESE) == index.name.endswith(CHINESE):
                    self.assertIn(f"]({topic.relative_to(docs).as_posix()})", guide)

    def test_portable_guides(self):
        with ZipFile(BytesIO(), "w") as archive:
            add_guides(archive)
            for stem in ("README", "pair"):
                for suffix in (".md", CHINESE):
                    page = Path(stem + suffix)
                    body = archive.read(f"{BUNDLE}/{page}").decode("utf8")
                    self.assertIn(f"]({translation(page)})", body)
                    for path, _ in local_links(body):
                        self.assertIn(f"{BUNDLE}/{path}", archive.namelist())
