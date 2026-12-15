"""Check the release workstation and download site, then prune old Pulse files on request."""

import argparse
from hashlib import sha256
from pathlib import Path
import shlex
import subprocess
from xml.etree import ElementTree
from zipfile import ZipFile

from build import (ASSET, BASE, DOWNLOAD, LICENSE_PAGE, RELEASE, ROOT, STORE,
                   STYLES, STYLESHEET, VERSION, license_html)
from release_check import fetch, latest_release


def check_local(directory, digest, checksum):
    archive = directory / ASSET
    if (sha256(archive.read_bytes()).hexdigest() != digest
            or (directory / (ASSET + '.sha256')).read_bytes() != checksum):
        raise ValueError('Local ZIP or checksum differs from GitHub')
    with ZipFile(archive) as package:
        for name in ('Pulse-Rust.exe', 'Pulse.Thermal.msi', 'Temperature.ps1', 'LICENSE.txt'):
            if package.read(name) != (directory / 'Pulse-Rust' / name).read_bytes():
                raise ValueError(f'Portable copy differs from release: {name}')
        license_text = package.read('LICENSE.txt').decode('utf-8').splitlines()
        if license_text != (ROOT / 'LICENSE').read_text(encoding='utf-8').splitlines():
            raise ValueError('Release license differs from repository')
    with ZipFile(directory / 'Store' / f'PulseMetrics-{VERSION}.0-x64.msix') as package:
        manifest = ElementTree.fromstring(package.read('AppxManifest.xml'))
        if license_text != package.read('LICENSE.txt').decode('utf-8').splitlines():
            raise ValueError('MSIX license differs from portable license')
        capabilities = [c.get('Name') for c in manifest.findall('./{*}Capabilities/*')]
        binaries = [name for name in package.namelist()
                    if name.lower().endswith(('.exe', '.msi', '.dll', '.sys', '.ps1'))]
        if (capabilities != ['runFullTrust'] or binaries != ['PulseMetrics.exe']
                or any(e.get('Category') == 'windows.service' for e in manifest.iter())):
            raise ValueError('Store package must contain only the standalone desktop client')
        identity = manifest.find('{*}Identity')
        languages = [r.get('Language') for r in manifest.findall('./{*}Resources/{*}Resource')]
        if (identity is None or identity.get('Name') != 'wangfangzhen.PulseMetrics'
                or identity.get('Version') != VERSION + '.0'
                or identity.get('ProcessorArchitecture') != 'x64'
                or languages[:1] != ['en-US'] or 'zh-CN' not in languages or package.testzip()):
            raise ValueError('Check local Store package identity, languages and integrity')


def check_site(digest, checksum):
    if fetch(BASE + STYLESHEET) != STYLES:
        raise ValueError('Live stylesheet differs from the build')
    for page, prefix, language in [('', '', 'en-US'), ('zh-CN/', '../', 'zh-CN')]:
        html = fetch(BASE + page).decode('utf-8')
        if f'rel="stylesheet" href="{prefix}{STYLESHEET}"' not in html:
            raise ValueError(f'Stale stylesheet link on {BASE + page}')
        links = [prefix + DOWNLOAD, prefix + DOWNLOAD + '.sha256', RELEASE, LICENSE_PAGE,
                 f'{STORE}?hl={language}']
        if digest not in html or any(f'href="{link}"' not in html for link in links):
            raise ValueError(f'Incorrect download links or checksum on {BASE + page}')
        terms = fetch(BASE + page + LICENSE_PAGE).decode('utf-8').replace('\r\n', '\n')
        if license_html(bool(page)) not in terms:
            raise ValueError(f'Incorrect license on {BASE + page + LICENSE_PAGE}')
    if (sha256(fetch(BASE + DOWNLOAD)).hexdigest() != digest
            or fetch(BASE + DOWNLOAD + '.sha256') != checksum):
        raise ValueError('Live ZIP or checksum differs from GitHub')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--instance', required=True, help='Workbench instance serving wfz521.com')
    parser.add_argument('--apply', action='store_true', help='Remove verified older release directories')
    args = parser.parse_args()
    digest, checksum = latest_release(VERSION, ASSET)
    check_local(ROOT / '发布', digest, checksum)
    check_site(digest, checksum)
    print(f'Local portable, MSIX, GitHub and website verified for {VERSION} ({digest})', flush=True)
    mode = 'apply' if args.apply else 'preview'
    tag = 'v' + VERSION
    script = Path(__file__).with_name('retention.py').read_text(encoding='utf-8')
    command = shlex.join(['python3', '-', tag, digest, sha256(checksum).hexdigest(), mode])
    result = subprocess.run(['workbench', 'exec', '-i', args.instance, '-c',
                             command + " <<'PULSE'\n" + script + "\nPULSE"],
                            check=True, stdout=subprocess.PIPE)
    print(result.stdout.decode('utf-8', errors='replace').strip())
    if f'Pulse verified {tag} {mode} old bytes='.encode() not in result.stdout:
        raise SystemExit('Remote verification did not complete')


if __name__ == '__main__':
    main()
