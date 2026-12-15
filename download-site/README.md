# Pulse Metrics download site

[English](https://wfz521.com/pulse/) · [简体中文](https://wfz521.com/pulse/zh-CN/)

## Release checklist

Use Python 3.11+ and PowerShell 7 on the release PC. Run the commands from the repository root. The final checks also use the authenticated Workbench CLI and Python 3 on the web server.

1. Use the version in `Cargo.toml` for the GitHub tag `vX.Y.Z` and the [Store build](../docs/Store.build.en.md) `X.Y.Z.0`. Put the MSIX under `发布/Store/`. In Partner Center check the package version, both listings and the certification status. Record submission and public availability separately.
2. Save the ZIP and its checksum from the [latest stable GitHub release](https://github.com/wang2000star/windows-stats/releases/latest) in `发布/`. Exit Pulse before updating `发布/Pulse-Rust/` from the verified ZIP. Only update the optional sensor service if the user has requested it. Verify that basic monitoring works without it.
3. Build the bilingual site. The builder checks the latest GitHub tag, both asset digests and the local ZIP. It calculates the displayed size from the file.

~~~powershell
$version = (Select-String Cargo.toml -Pattern '^version = "([0-9.]+)"').Matches[0].Groups[1].Value
python -B download-site/build.py "发布/Pulse-Rust-$version-win-x64.zip"
~~~

4. Publish only the contents of `target/pulse-site/vX.Y.Z/` under `/pulse/`. Stage assets and versioned downloads first, then switch the HTML pages. Serve UTF-8 HTML with directory indexes enabled. A Git push alone does not update the website.
5. Preview and then apply retention. Set `PULSE_INSTANCE` to the Workbench instance ID for the website. Use a single deployment at a time.

~~~powershell
python -B download-site/verify.py --instance $env:PULSE_INSTANCE
python -B download-site/verify.py --instance $env:PULSE_INSTANCE --apply
~~~

Both commands compare the local portable files, local MSIX metadata, GitHub release, both public landing pages, public ZIP and checksum, and the files on the origin. Check the live Store status in Partner Center separately.

Keep only the current stable download on the web server. The apply step removes older Pulse ZIPs and their checksums under the site's `download/vX.Y.Z/` directories. It skips newer versions, links and mixed directories. Review any skipped paths. GitHub retains earlier releases for rollback. Share the landing page for a durable download link.

Run offline tests with `python -B -m unittest discover -s download-site -v`.
