"""Run on the web host after verifying the public downloads."""

from hashlib import sha256
from pathlib import Path
import re
import sys


def version_key(tag):
    if not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', tag):
        raise ValueError(f'Invalid release tag: {tag}')
    return tuple(map(int, tag[1:].split('.')))


def prune(root, tag, digest, checksum_digest, apply=False):
    current = version_key(tag)
    if root.resolve(strict=True) != root:
        raise ValueError('Unexpected download directory or symlink')
    archive = root / tag / f'Pulse-Rust-{tag[1:]}-win-x64.zip'
    for path, expected in [(archive, digest), (archive.with_suffix('.zip.sha256'), checksum_digest)]:
        if (path.resolve(strict=True) != path or not path.is_file()
                or sha256(path.read_bytes()).hexdigest() != expected):
            raise ValueError(f'Unverified live file: {path}')

    total = 0
    for folder in sorted(root.iterdir()):
        if not re.fullmatch(r'v[0-9]+\.[0-9]+\.[0-9]+', folder.name):
            continue
        if version_key(folder.name) >= current:
            continue
        if folder.is_symlink() or not folder.is_dir() or folder.resolve() != folder:
            print('Skipped unsafe path', folder)
            continue
        name = f'Pulse-Rust-{folder.name[1:]}-win-x64.zip'
        files = list(folder.iterdir())
        if any(p.name not in {name, name + '.sha256'} or p.is_symlink()
               or not p.is_file() or p.resolve() != p for p in files):
            print('Skipped mixed or linked directory', folder)
            continue
        for path in files:
            total += path.stat().st_size
            print('Deleting' if apply else 'Would delete', path)
            if apply:
                path.unlink()
        if apply:
            folder.rmdir()
    return total


if __name__ == '__main__':
    tag, digest, checksum_digest, mode = sys.argv[1:]
    size = prune(Path('/var/www/wfz521/pulse/download'), tag, digest, checksum_digest, mode == 'apply')
    print(f'Pulse verified {tag} {mode} old bytes={size}')
