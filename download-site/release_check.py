"""Verify a stable release against GitHub's asset metadata and checksum."""
from hashlib import sha256
import json
import os
import subprocess
from urllib.request import urlopen

REPO = 'wang2000star/windows-stats'


def fetch(url):
    if os.name == 'nt':
        # Use Windows' system proxy and certificate store, including on developer PCs.
        command = ("$ErrorActionPreference='Stop'; "
                   "$response=Invoke-WebRequest -Uri $env:PULSE_DOWNLOAD -TimeoutSec 45; "
                   "$response.RawContentStream.Position=0; "
                   "$response.RawContentStream.CopyTo([Console]::OpenStandardOutput())")
        return subprocess.check_output(['pwsh', '-NoProfile', '-NonInteractive', '-Command', command],
                                       env={**os.environ, 'PULSE_DOWNLOAD': url})
    with urlopen(url, timeout=45) as response:
        return response.read()


def latest_release(version, asset):
    release = json.loads(fetch(f'https://api.github.com/repos/{REPO}/releases/latest'))
    tag = f'v{version}'
    if release['tag_name'] != tag or release['draft'] or release['prerelease']:
        raise ValueError(f'Cargo version {tag} does not match latest stable GitHub release')
    assets = {f['name']: f['digest'] for f in release['assets']}
    name = asset + '.sha256'
    checksum = fetch(f'https://github.com/{REPO}/releases/download/{tag}/{name}')
    digest, filename = checksum.decode('ascii').split()
    if (filename != asset or assets[name] != 'sha256:' + sha256(checksum).hexdigest()
            or assets[asset] != 'sha256:' + digest):
        raise ValueError('Release assets disagree with GitHub checksums')
    return digest, checksum
