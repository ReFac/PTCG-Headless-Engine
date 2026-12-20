"""Keep documentation, source links and the generated card directory navigable."""
from pathlib import Path
import re
from unittest import TestCase
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[2]


class NavigationTests(TestCase):
    def test_repository_links_resolve(self):
        pages = [ROOT / "README.md", ROOT / "data/sets/README.md",
                 *(ROOT / "docs").rglob("*.md"), *(ROOT / "reports").rglob("*.md")]
        for page in pages:
            body = page.read_text(encoding="utf8")
            for link in re.findall(r"\]\(([^\s)]+)\)", body):
                url = urlsplit(link)
                if url.scheme or url.netloc:
                    continue
                with self.subTest(page=page.relative_to(ROOT), link=link):
                    target = (page.parent / unquote(url.path)).resolve() if url.path else page
                    self.assertTrue(target.is_relative_to(ROOT) and target.exists(), link)

    def test_guide_links_to_each_topic(self):
        docs = ROOT / "docs"
        guide = (docs / "README.md").read_text(encoding="utf8")
        for topic in docs.rglob("*.md"):
            if topic.name != "README.md":
                self.assertIn(f"]({topic.relative_to(docs).as_posix()})", guide)
