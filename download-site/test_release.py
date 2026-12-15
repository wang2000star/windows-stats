from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch

from retention import prune


class RetentionTests(TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.current = self.make_package('0.15.0')
        self.old = self.make_package('0.9.1')

    def make_package(self, version):
        folder = self.root / ('v' + version)
        folder.mkdir()
        archive = folder / f'Pulse-Rust-{version}-win-x64.zip'
        archive.write_bytes(b'zip')
        archive.with_suffix('.zip.sha256').write_bytes(b'sum')
        return archive

    def run_prune(self, apply=True):
        return prune(self.root, 'v0.15.0', sha256(b'zip').hexdigest(), sha256(b'sum').hexdigest(), apply)

    def test_only_older_releases(self):
        newer = self.make_package('0.16.0')
        mixed = self.make_package('0.14.0')
        (mixed.parent / 'notes').write_bytes(b'leave me')
        self.assertEqual(self.run_prune(False), 6)
        self.assertTrue(self.old.exists())
        self.assertEqual(self.run_prune(), 6)
        self.assertFalse(self.old.parent.exists())
        for retained in (newer, mixed, self.current):
            self.assertTrue(retained.exists())
        self.assertEqual(self.run_prune(), 0)

    def test_bad_live_checksum_stops_cleanup(self):
        self.current.with_suffix('.zip.sha256').write_bytes(b'bad')
        with self.assertRaises(ValueError):
            self.run_prune()
        self.assertTrue(self.old.exists())

    def test_linked_directory_is_untouched(self):
        other = self.root / 'other'
        self.old.parent.rename(other)
        try:
            self.old.parent.symlink_to(other, target_is_directory=True)
        except OSError as exc:
            self.skipTest(str(exc))
        self.assertEqual(self.run_prune(), 0)
        self.assertTrue(self.old.exists())


class SiteTests(TestCase):
    def test_store_and_portable_links(self):
        import build

        with TemporaryDirectory() as folder, patch.object(build, 'OUT', Path(folder)):
            for zh, page, language in [(False, '', 'en-US'), (True, 'zh-CN', 'zh-CN')]:
                build.render(zh, '0' * 64, 1.0)
                html = (Path(folder) / page / 'index.html').read_text(encoding='utf-8')
                self.assertIn(f'href="https://apps.microsoft.com/detail/9ndk70j22nx7?hl={language}"', html)
                self.assertIn(f'href="{build.RELEASE}"', html)
                self.assertIn('id="editions"', html)
                prefix = '../' if zh else ''
                css_hash = sha256(build.STYLES).hexdigest()[:16]
                self.assertIn(f'href="{prefix}assets/site.css?v={css_hash}"', html)

    def test_both_locales_must_be_current(self):
        from verify import BASE, DOWNLOAD, LICENSE_PAGE, RELEASE, STORE, check_site, license_html
        from build import STYLES, STYLESHEET

        digest = sha256(b'zip').hexdigest()
        pages = {BASE + DOWNLOAD: b'zip', BASE + DOWNLOAD + '.sha256': b'sum'}
        pages[BASE + STYLESHEET] = STYLES
        for page, prefix, language in [('', '', 'en-US'), ('zh-CN/', '../', 'zh-CN')]:
            pages[BASE + page] = (digest + f' href="{prefix}{DOWNLOAD}" href="{RELEASE}" '
                                  f'rel="stylesheet" href="{prefix}{STYLESHEET}" '
                                  f'href="{STORE}?hl={language}" '
                                  f'href="{prefix}{DOWNLOAD}.sha256" href="{LICENSE_PAGE}"').encode()
            pages[BASE + page + LICENSE_PAGE] = license_html(bool(page)).encode()
        with patch('verify.fetch', side_effect=pages.__getitem__):
            check_site(digest, b'sum')
            with patch.dict(pages, {BASE + STYLESHEET: b'old CSS'}):
                with self.assertRaisesRegex(ValueError, 'stylesheet'):
                    check_site(digest, b'sum')
            stale = pages[BASE].replace(STYLESHEET.encode(), b'assets/site.css')
            with patch.dict(pages, {BASE: stale}):
                with self.assertRaisesRegex(ValueError, 'stylesheet'):
                    check_site(digest, b'sum')
            pages[BASE + LICENSE_PAGE] = b'missing'
            with self.assertRaises(ValueError):
                check_site(digest, b'sum')
            pages[BASE + LICENSE_PAGE] = license_html(False).encode()
            pages[BASE + 'zh-CN/'] = pages[BASE + 'zh-CN/'].replace(b'?hl=zh-CN', b'?hl=en-US')
            with self.assertRaises(ValueError):
                check_site(digest, b'sum')
