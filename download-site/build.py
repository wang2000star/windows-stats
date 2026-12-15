"""Build the static site from a verified GitHub release, using Python 3.11+."""
from hashlib import sha256
from html import escape
from pathlib import Path
from shutil import copyfile
import argparse
import re
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
STYLES = (HERE / 'site.css').read_text(encoding='utf-8').encode('utf-8')
STYLESHEET = 'assets/site.css?v=' + sha256(STYLES).hexdigest()[:16]
BASE = 'https://wfz521.com/pulse/'
REPO = 'https://github.com/wang2000star/windows-stats'
STORE = 'https://apps.microsoft.com/detail/9ndk70j22nx7'
VERSION = tomllib.loads((ROOT / 'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
if not re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', VERSION):
    raise ValueError('Only stable x.y.z versions can be published')
ASSET = f'Pulse-Rust-{VERSION}-win-x64.zip'
DOWNLOAD = f'download/v{VERSION}/{ASSET}'
RELEASE = f'{REPO}/releases/download/v{VERSION}/{ASSET}'
OUT = ROOT / 'target' / 'pulse-site' / f'v{VERSION}'
LICENSE_PAGE = 'license-1.0.html'
CONTACT = REPO + '/issues'


def license_html(zh):
    source = (ROOT / 'LICENSE').read_text(encoding='utf-8')
    header, body = source.split('\nEnglish\n')
    en, cn = body.split('\n简体中文\n')
    parts = [f'<p>{escape(header.strip()).replace(chr(10), "<br>")}</p>']
    for block in (cn if zh else en).strip().split('\n\n'):
        heading, sep, paragraph = block.partition('\n')
        if sep:
            parts.append(f'<h2>{escape(heading)}</h2>')
        parts.append(f'<p>{escape(paragraph if sep else block)}</p>')
    label = '在 GitHub 咨询授权' if zh else 'Ask about licensing on GitHub'
    return '\n'.join(parts).replace('\n' + CONTACT + '</p>', f'</p><p><a href="{CONTACT}">{label}</a></p>')


def policy(zh):
    # Only the headings, lists, inline code, emphasis and support link used in our policies.
    path = ROOT / ('PRIVACY.md' if zh else 'PRIVACY.en.md')
    parts = []
    listing = False
    for line in path.read_text(encoding='utf-8').splitlines()[3:]:
        if not line.strip():
            continue
        item = line.startswith('- ')
        if listing != item:
            parts.append('<ul>' if item else '</ul>')
            listing = item
        if line.startswith('## '):
            parts.append(f'<h2>{escape(line[3:])}</h2>')
            continue
        text = escape(line.removeprefix('- '))
        text = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', text)
        text = re.sub(r'`([^`]+)`', r'<code>\1</code>', text)
        text = re.sub(r'\[([^\]]+)\]\((https://github.com/[^)]+)\)', r'<a href="\2">\1</a>', text)
        tag = 'li' if item else 'p'
        parts.append(f'<{tag}>{text}</{tag}>')
    if listing:
        parts.append('</ul>')
    return '\n'.join(parts)


def icon(name):
    paths = {
        'box': 'M3 7 12 2l9 5v10l-9 5-9-5ZM3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
        'pulse': 'M2 12h5l3-8 4 16 3-8h5',
        'layers': 'M2 7 12 2l10 5-10 5ZM2 12l10 5 10-5M2 17l10 5 10-5',
        'store': 'M4 7h16l1 14H3L4 7ZM8 9V6a4 4 0 0 1 8 0v3',
        'download': 'M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4',
        'arrow': 'M5 19 19 5M6 5h13v13',
        'globe': 'M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M2 12h20M12 2C6 7 6 17 12 22 18 17 18 7 12 2Z',
        'expand': 'M4 10V4h6m4 0h6v6m0 4v6h-6m-4 0H4v-6',
        'close': 'M6 6l12 12M6 18 18 6',
        'cpu': 'M5 5h14v14H5zM9 9h6v6H9zM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3',
        'ram': 'M2 6h20v11H2zM6 10v3m4-3v3m4-3v3m4-3v3M6 17v2m4-2v2m4-2v2m4-2v2',
        'gpu': 'M3 4h18v13H3zM8 21h8m-4-4v4M7 12l3-3 3 3 4-4',
        'net': 'M3 7q9-8 18 0M6 11q6-6 12 0m-9 4q3-3 6 0m-3 4h.01',
    }
    return f'<svg aria-hidden="true" viewBox="0 0 24 24"><path d="{paths[name]}"/></svg>'


def render(zh, digest, size, slug=''):
    def t(en, cn):
        return cn if zh else en

    store_url = STORE + '?hl=' + t('en-US', 'zh-CN')
    lang = t('en', 'zh-CN')
    prefix = t('', '../')
    sub = t('', 'zh-CN/')
    alt = t('zh-CN/', '../') + slug
    destination = OUT / sub / (slug or 'index.html')
    destination.parent.mkdir(parents=True, exist_ok=True)
    privacy_label = t('Privacy policy', '隐私政策')
    license_label = t('License', '许可条款')
    heading = license_label if slug == LICENSE_PAGE else privacy_label
    setup = t('Installation', '安装指南')
    title = (heading + ' · Pulse Metrics' if slug else
             t('Pulse Metrics · Windows 11 taskbar monitor', 'Pulse Metrics · Windows 11 任务栏系统监控'))
    description = t('Monitor CPU, memory, GPU and network traffic from your Windows 11 taskbar. Free for noncommercial use. Commercial use requires a license.',
                    '在 Windows 11 任务栏查看 CPU、内存、显卡和网速。非商业用途免费，商用须授权。')
    if slug == LICENSE_PAGE:
        description = t('Pulse Metrics noncommercial license and commercial licensing inquiries.',
                        'Pulse Metrics 非商业使用许可与商业授权咨询。')
    elif slug == 'privacy.html':
        description = t('What Pulse Metrics reads on your PC, what it stores and how to delete your settings.',
                        '了解 Pulse Metrics 在本机读取、保留的数据及偏好设置的删除方法。')
    cells = [
        ('cpu', '01-CPU', 'CPU', t('CPU load and top processes · Temperature shown with enhanced monitoring in the portable edition', 'CPU 负载和高占用进程 · 温度仅限便携版增强监控')),
        ('ram', '03-Memory', t('Memory', '内存'), t('Available memory and private working sets', '可用内存与进程专用工作集')),
        ('gpu', '04-GPU', 'GPU', t('GPU engine activity and video memory', '显卡引擎负载与显存用量')),
        ('net', '02-Network', t('Network', '网络'), t('Network traffic · Per-process speeds shown with enhanced monitoring in the portable edition', '网络收发速率 · 进程网速仅限便携版增强监控')),
    ]
    assets = prefix + 'assets/'
    image = assets + t('en-US/', 'zh-CN/')
    links = ''.join(
        f'<a href="{image}{name}.png" data-caption="{caption}" aria-current="{str(i == 0).lower()}">{icon(key)}{label}</a>'
        for i, (key, name, label, caption) in enumerate(cells)
    )
    if slug:
        content = f"""
        <article class="policy">
          <a href="./">← {t('Back to Pulse Metrics', '返回 Pulse Metrics')}</a>
          <h1>{heading}</h1>
          {license_html(zh) if slug == LICENSE_PAGE else policy(zh)}
        </article>"""
    else:
        content = f"""
        <section class="hero wrap">
          <div class="copy">
            <div class="meta"><span class="dot"></span>v{VERSION} <b>·</b> WINDOWS 11 <b>/</b> x64</div>
            <h1>{t('Your PC,', '电脑状态，')}<br><span>{t('at a glance.', '一目了然。')}</span></h1>
            <p class="lead">{t('See CPU load, memory, GPU and network speeds in your taskbar. Click a reading to find out which app is slowing you down.', '在任务栏查看 CPU、内存、显卡和网速。电脑变慢时，点开一项指标，看看是哪个程序占用了资源。')}</p>
            <div class="actions">
              <a class="primary" href="{store_url}">{icon('store')}Microsoft Store</a>
              <a class="secondary" href="{prefix}{DOWNLOAD}" download>{icon('download')}{t('Portable ZIP', '下载便携版 ZIP')}</a>
            </div>
            <p class="edition">{t('The Store edition runs without a system service. Only the portable ZIP offers optional CPU temperature and per-process network speeds.', '商店版提供基础监控，无需系统服务。仅便携版可选开启 CPU 温度和进程网速。')} <a href="#editions">{t('Compare editions', '查看版本区别')}</a></p>
            <p class="fine">ZIP · {size:.1f} MiB · <a href="{RELEASE}">{t('GitHub mirror', 'GitHub 镜像下载')}</a> · <a href="{prefix}{DOWNLOAD}.sha256" download>SHA-256</a></p>
            <p class="fine">{t('Free for noncommercial use', '非商业用途免费')} · <a href="{LICENSE_PAGE}">{t('Commercial use requires a license', '商用须授权')}</a></p>
          </div>
          <figure aria-label="{t('Panel previews', '面板预览')}">
            <a id="preview" class="preview" href="{image}01-CPU.png" aria-label="{t('Enlarge screenshot', '放大查看截图')}">
              <img src="{image}01-CPU.png" alt="{cells[0][3]}" width="1600" height="1440" fetchpriority="high">
              <span>{icon('expand')}</span>
            </a>
            <div class="choices">{links}</div>
            <figcaption aria-live="polite">{cells[0][3]}</figcaption>
          </figure>
        </section>
        <section class="wrap performance" aria-labelledby="performance">
          <svg class="wave" aria-hidden="true" viewBox="0 0 320 140">
            <path d="M3 77H85L103 48 129 113 159 14 184 90 202 59 215 77H320"/>
          </svg>
          <h2 id="performance">{t('Light on resources', '轻量常驻任务栏')}</h2>
          <p>{t('Built in Rust with native Windows APIs, Pulse updates key readings every second. With panels closed, it checks memory details and process counts every 10 seconds to save CPU time.', 'Pulse 使用 Rust 和 Windows 原生接口，每秒刷新主要指标。收起面板后，内存明细和进程数每 10 秒采集一次，减少后台开销。')}</p>
          <dl>
            <div><dt>{icon('cpu')}{t('Average CPU usage', '平均 CPU 占用')}</dt><dd>&lt;0.01<span>%</span></dd></div>
            <div><dt>{icon('ram')}{t('Private working set', '平均专用工作集')}</dt><dd>31.6 <span>MiB</span></dd></div>
            <div><dt>{icon('layers')}{t('Total working set', '平均总工作集')}</dt><dd>72.0 <span>MiB</span></dd></div>
          </dl>
          <details>
            <summary>{icon('pulse')}<span>{t('Store edition 0.15.3.0 · Windows 11 x64 · 60-second sample', '商店版 0.15.3.0 · Windows 11 x64 · 60 秒实测')}</span><span>{t('Test method', '测试说明')}</span></summary>
            <p>{t('We measured the main process on one PC with the optional service off. CPU usage is relative to all 16 logical processors. Memory figures average 60 readings. The total includes shared pages. Results vary by device and workload.', '在一台电脑上测量主进程，未运行便携版采集服务。CPU 按整机 16 个逻辑处理器计算，内存取 60 次采样均值，总工作集含共享页。实际占用随设备和负载变化。')}</p>
          </details>
        </section>
        <section id="editions" class="wrap" aria-labelledby="compare">
          <h2 id="compare">{t('Choose your edition', '选择适合你的版本')}</h2>
          <p>{t('Both editions show CPU usage, memory, GPU activity and overall network speeds.', '两版都支持 CPU 占用、内存、显卡负载和整机网速监控。')}</p>
          <div class="options">
            <article>
              <h3>{icon('store')}Microsoft Store</h3>
              <p>{t('Install from the Store for everyday monitoring.', '从商店安装，适合日常查看电脑状态。')}</p>
              <dl>
                <div><dt>{t('System service', '采集服务')}</dt><dd>{t('No service installed', '无需安装')}</dd></div>
                <div><dt>{t('CPU temperature', 'CPU 温度')}</dt><dd>{t('Unavailable', '不支持')}</dd></div>
                <div><dt>{t('Per process', '进程网络')}</dt><dd>{t('TCP connection counts', '显示 TCP 连接数')}</dd></div>
              </dl>
              <a href="{store_url}">{t('Open Microsoft Store', '前往 Microsoft Store')}{icon('arrow')}</a>
            </article>
            <article>
              <h3>{icon('box')}{t('Portable ZIP', '便携版 ZIP')}</h3>
              <p>{t('Extract and run. Enable enhanced monitoring for more detail.', '解压即用，可按需开启增强监控。')}</p>
              <dl>
                <div><dt>{t('System service', '采集服务')}</dt><dd>{t('Off by default. Admin approval to install.', '默认关闭，安装需管理员确认')}</dd></div>
                <div><dt>{t('CPU temperature', 'CPU 温度')}</dt><dd>{t('Enhanced mode on supported hardware', '增强监控可用，需硬件支持')}</dd></div>
                <div><dt>{t('Per process', '进程网络')}</dt><dd>{t('TCP counts, plus live speeds in enhanced mode', '默认显示 TCP 连接数，增强监控可看实时网速')}</dd></div>
              </dl>
              <a href="{prefix}{DOWNLOAD}" download>{t('Download ZIP', '下载便携版')}{icon('download')}</a>
            </article>
          </div>
          <p class="fine">{t('The website and GitHub offer the same portable ZIP.', '官网和 GitHub 提供相同的便携版 ZIP。')} <a href="{RELEASE}">{t('GitHub mirror', 'GitHub 镜像下载')}</a></p>
        </section>
        <section id="install" class="wrap guide">
          <div class="headline"><h2>{t('Portable setup', '便携版安装指南')}</h2>
          <a href="{REPO}/releases/tag/v{VERSION}">{t('Release notes', '版本说明')}{icon('arrow')}</a></div>
          <ol>
            <li><h3>{t('Extract the ZIP', '完整解压')}</h3><p>{t('Compare the SHA-256 with the GitHub release, then extract all files to a permanent folder. The portable app and installer are unsigned.', '对照 GitHub 发布页的 SHA-256 核对文件，再解压到固定目录。便携版程序和安装包均未签名。')}</p></li>
            <li><h3>{t('Open Pulse-Rust.exe', '运行 Pulse-Rust.exe')}</h3><p>{t('Start the portable app as a standard user. Right-click the bar to change language, layout and metrics. Hold Ctrl and drag to move it.', '双击即可用普通权限运行。右键监控条，选择「Language / 语言 → 简体中文」。按住 Ctrl 拖动可自由定位。')}</p></li>
            <li><h3>{t('Optional monitoring', '可选增强监控')}</h3><p>{t('Leave the box unchecked for basic monitoring. For CPU temperature and per-process speeds, check it on first launch or right-click the bar and choose Enhanced monitoring. Installing the service requires administrator approval.', '默认不勾选即可使用基础监控。首次启动时勾选，或右键选择「增强监控」，可启用 CPU 温度和进程网速。安装服务需要管理员确认。')}</p></li>
          </ol>
          <details><summary>{t('How do I verify the download?', '如何校验下载的文件？')}</summary>
            <p>{t('Run this in PowerShell in your download folder and compare the result with the hash below.', '在下载目录打开 PowerShell，执行命令后与下方校验值对比。')}</p>
            <pre>Get-FileHash .\\{ASSET} -Algorithm SHA256</pre><code>{digest}</code>
          </details>
          <details><summary>{t('How do I switch languages or upgrade?', '如何切换语言或更新版本？')}</summary>
            <p>{t('Choose Language / 语言 on the right-click menu. English is the default. Pulse remembers your choice. To update, exit Pulse before replacing files or upgrading the service.', '右键菜单中的「Language / 语言」可在英文和简体中文之间切换，默认英文并记住你的选择。升级程序或服务前请先右键退出 Pulse。')}</p>
          </details>
          <details><summary>{t('Where does my data go?', '监控数据会上传吗？')}</summary>
            <p>{t('Readings stay in memory on your PC. Pulse saves your preferences locally. The router test contacts your local gateway only when you start it. All previews above use sample data.', '监控读数只保留在本机内存，界面偏好存储在本地。仅在你主动测试时向本地网关发出请求。网页上的截图均使用示例数据。')} <a href="privacy.html">{privacy_label}</a></p>
          </details>
        </section>
        <dialog aria-label="{t('Screenshot', '应用截图')}"><form method="dialog"><button aria-label="{t('Close', '关闭')}" autofocus>{icon('close')}</button></form><img alt=""></dialog>
        <script src="{assets}preview.js" defer></script>"""
    destination.write_text(f"""<!doctype html>
<html lang="{lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width,initial-scale=1">
  <title>{title}</title>
  <meta name="description" content="{description}">
  <link rel="canonical" href="{BASE}{sub}{slug}">
  <link rel="alternate" hreflang="en" href="{BASE}{slug}">
  <link rel="alternate" hreflang="zh-CN" href="{BASE}zh-CN/{slug}">
  <link rel="alternate" hreflang="x-default" href="{BASE}{slug}">
  <meta property="og:title" content="{title}">
  <meta property="og:description" content="{description}">
  <meta property="og:image" content="{BASE}assets/{t('en-US','zh-CN')}/01-CPU.png">
  <link rel="icon" href="{assets}pulse.svg" type="image/svg+xml">
  <link rel="stylesheet" href="{prefix}{STYLESHEET}">
</head>
<body>
  <header><nav class="wrap">
    <a class="brand" href="./"><img src="{assets}pulse.svg" width="36" height="36" alt="">Pulse Metrics</a>
    <a class="guide-link" href="./#install">{setup}</a>
    <a href="{REPO}">GitHub{icon('arrow')}</a>
    <a class="lang" href="{alt}" lang="{t('zh-CN','en')}" hreflang="{t('zh-CN','en')}">{icon('globe')}{t('简体中文','English')}</a>
  </nav></header>
  <main>{content}</main>
  <footer class="wrap">
    <a href="./" class="foot-logo"><img src="{assets}pulse.svg" width="24" height="24" alt="">Pulse Metrics</a>
    <a href="{REPO}/issues">{t('Support','问题反馈')}</a>
    <a href="privacy.html">{privacy_label}</a>
    <a href="{LICENSE_PAGE}">{license_label}</a>
    <a href="https://beian.miit.gov.cn/">豫ICP备2026051617号-1</a>
  </footer>
</body>
</html>
""", encoding='utf-8')


def build(archive):
    from release_check import latest_release
    digest, checksum = latest_release(VERSION, ASSET)
    if sha256(archive.read_bytes()).hexdigest() != digest:
        raise SystemExit('Expected the published GitHub ZIP, not a local rebuild.')
    root = OUT / 'assets'
    root.mkdir(parents=True, exist_ok=True)
    (root / 'site.css').write_bytes(STYLES)
    for name in ('pulse.svg', 'preview.js'):
        copyfile(HERE / name, root / name)
    for lang in ('en-US', 'zh-CN'):
        (root / lang).mkdir(exist_ok=True)
        for name in ('01-CPU', '02-Network', '03-Memory', '04-GPU'):
            path = ROOT / 'docs' / 'images' / lang / (name + '.png')
            copyfile(path, root / lang / path.name)
    binary = OUT / DOWNLOAD
    binary.parent.mkdir(parents=True, exist_ok=True)
    copyfile(archive, binary)
    binary.with_suffix('.zip.sha256').write_bytes(checksum)
    for zh in (False, True):
        for slug in ('', 'privacy.html', LICENSE_PAGE):
            render(zh, digest, binary.stat().st_size / 1048576, slug)
    print(OUT)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('zip', type=Path, help=RELEASE)
    build(parser.parse_args().zip)
