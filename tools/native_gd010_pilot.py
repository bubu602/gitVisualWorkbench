#!/usr/bin/env python3
"""External Linux GD010 pilot: ordinary installed UI, no in-process probe.

Never produces a V3 gate manifest or signature/acceptance assertion. Run only
on a dedicated disposable native runner with the exact candidate DEB installed.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import time

PREFIX = Path('/opt/gitdock')
APP_REL = Path('bin/GitDock')
CORE_REL = Path('bin/gitdock-core')
PROVENANCE_REL = Path('share/gitdock/candidate-provenance.json')
TITLE = 'GitDock — Git Visual Workbench'

class PilotError(RuntimeError):
    pass


def require(ok, message):
    if not ok:
        raise PilotError(message)


def digest(p):
    with p.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def canonical_file(p):
    require(p.is_absolute() and p.is_file() and not p.is_symlink() and p.resolve() == p,
            'Select an absolute canonical regular file')
    return p


def run(args, *, env=None, timeout=30):
    result = subprocess.run([str(a) for a in args], env=env, timeout=timeout,
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    require(result.returncode == 0, f'Native tool failed: {Path(args[0]).name}, exit {result.returncode}')
    return result.stdout.decode('utf-8', errors='strict').strip()


def tool(n):
    p = shutil.which(n, path="/usr/bin:/bin")
    require(p, f'Required external native tool unavailable: {n}')
    return str(Path(p).resolve())


def inventory(root):
    """Every file, directory, link, mode and byte digest; never follow links."""
    out = {}
    require(root.is_dir() and not root.is_symlink(), 'Missing or linked inventory root')
    def walk(p):
        for item in sorted(p.iterdir()):
            key = item.relative_to(root).as_posix()
            md = item.lstat()
            mode = stat.S_IMODE(md.st_mode)
            if stat.S_ISLNK(md.st_mode):
                link = os.readlink(item)
                require(not Path(link).is_absolute() and item.resolve().is_relative_to(root), 'Escaping inventory symlink')
                out[key] = ['link', mode, link]
            elif stat.S_ISDIR(md.st_mode):
                out[key] = ['directory', mode]
                walk(item)
            elif stat.S_ISREG(md.st_mode):
                out[key] = ['file', mode, md.st_size, digest(item)]
            else:
                raise PilotError('Unexpected special file in inventory')
            require(len(out) <= 20000, 'Inventory exceeds bounded file count')
    walk(root)
    return out


def inventory_digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def validate_provenance(p, candidate, git_hash):
    require(p.get('schema') == 'gitdock-native-candidate-build-v1' and p.get('candidate') == candidate
            and p.get('native_system') == 'Linux' and p.get('compiled_git_sha256') == git_hash
            and p.get('formal_release_approved_at_packaging') is False
            and p.get('requires_independent_native_signature_and_v3_acceptance') is True,
            'Package lacks exact production-identity candidate provenance')


def verify_install(args, scratch):
    package = canonical_file(args.package)
    git = canonical_file(args.git)
    require(re.fullmatch(r'[0-9a-f]{40}', args.candidate) and re.fullmatch(r'[0-9a-f]{64}', args.package_sha256), 'Invalid candidate or approved package digest')
    require(digest(package) == args.package_sha256, 'Package digest mismatch')
    require(run([tool('dpkg-deb'), '-f', package, 'Package']) == 'gitdock', 'Preview/non-candidate package refused')
    version = run([tool('dpkg-deb'), '-f', package, 'Version'])
    arch = run([tool('dpkg-deb'), '-f', package, 'Architecture'])
    require(arch == run([tool('dpkg'), '--print-architecture']), 'Package architecture is not native')
    status = run([tool('dpkg-query'), '-W', '-f=${Status}\n${Version}\n${Architecture}\n', 'gitdock']).splitlines()
    require(status == ['install ok installed', version, arch], 'Exact production package is not installed via native dpkg')
    extract = scratch / 'deb-reference'
    extract.mkdir()
    run([tool('dpkg-deb'), '-x', package, extract], timeout=120)
    ref = extract / PREFIX.relative_to('/')
    require(PREFIX.resolve() == PREFIX and ref.resolve() == ref, 'Expected exact installed prefix')
    reference = inventory(ref)
    installed = inventory(PREFIX)
    require(reference == installed, 'Installed package payload does not match exact DEB bytes, paths and modes')
    app = canonical_file(PREFIX / APP_REL)
    core = canonical_file(PREFIX / CORE_REL)
    prov = canonical_file(PREFIX / PROVENANCE_REL)
    for x in [app, core]:
        require(os.access(x, os.X_OK), 'Packaged executable is not executable')
    pin = digest(git)
    provenance = json.loads(prov.read_text(encoding='utf-8'))
    validate_provenance(provenance, args.candidate, pin)
    require(run([git, '--version']).startswith('git version '), 'Approved native Git is unavailable')
    return installed, {'candidate': args.candidate, 'package_sha256': digest(package), 'package_version': version,
                       'package_architecture': arch, 'provenance_sha256': digest(prov),
                       'installed_payload_sha256': inventory_digest(installed), 'app_sha256': digest(app),
                       'core_sha256': digest(core), 'approved_git_sha256': pin, 'native_package_installed': True}


def png_dimensions(p):
    with p.open('rb') as f:
        raw = f.read(24)
    require(len(raw) == 24 and raw[:8] == b'\x89PNG\r\n\x1a\n' and raw[12:16] == b'IHDR', 'External screenshot is not PNG')
    return struct.unpack('>II', raw[16:24])


class Driver:
    def __init__(self, proc, repo, git, scratch):
        import pyatspi
        self.a = pyatspi
        self.proc, self.repo, self.git, self.scratch = proc, repo, git, scratch
        self.steps = []
        self.x = tool('xdotool')
        self.capture = tool('import')

    def wait(self, description, condition, timeout=25):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            require(self.proc.poll() is None, 'Installed application exited before observation')
            try:
                value = condition()
                if value:
                    return value
            except (RuntimeError, LookupError):
                pass  # transient native accessibility tree during UI transition
            time.sleep(0.2)
        raise PilotError(f'External accessibility observation timed out: {description}')

    def showing(self, n):
        return n.getState().contains(self.a.STATE_SHOWING)

    def children(self, n):
        found = []
        stack = [n]
        while stack:
            item = stack.pop()
            if item is None:
                continue
            found.append(item)
            require(len(found) <= 10000, 'Accessibility tree exceeds bounded node count')
            stack.extend(item.getChildAtIndex(i) for i in range(item.childCount))
        return [item for item in found if item is not None and self.showing(item)]

    def application(self):
        desktop = self.a.Registry.getDesktop(0)
        apps = [desktop.getChildAtIndex(i) for i in range(desktop.childCount)]
        # Actual OS PID from AT-SPI, not an app label or ambient window.
        exact = [a for a in apps if a is not None and a.get_process_id() == self.proc.pid]
        require(len(exact) <= 1, 'Ambiguous PID accessibility application')
        return exact[0] if exact else None

    def nodes(self):
        app = self.application()
        return self.children(app) if app is not None else []

    def label(self, n):
        text = n.name or ''
        try:
            val = n.queryText()
            if 0 < val.characterCount <= 10000:
                t = val.getText(0, val.characterCount)
                if t and t != text:
                    text += '\n' + t
        except (NotImplementedError, RuntimeError, AttributeError):
            pass
        return text

    def named(self, names, roles=None, root=None):
        nodes = self.children(root) if root is not None else self.nodes()
        exact = [n for n in nodes if n.name in names and (roles is None or n.getRoleName() in roles)]
        require(len(exact) <= 1, f'Ambiguous visible control: {names}')
        return exact[0] if exact else None

    def button(self, names, root=None):
        n = self.wait('button ' + str(names), lambda: self.named(names, {'push button'}, root))
        require(n.getState().contains(self.a.STATE_ENABLED), 'Exact button is disabled')
        # Resolve the physical control through the externally observed AT-SPI
        # tree, then send a real X11 click. A synchronous accessibility
        # doAction can deadlock when Qt enters a nested modal event loop.
        rect=n.queryComponent().getExtents(self.a.DESKTOP_COORDS)
        require(rect.width>0 and rect.height>0 and rect.x>=0 and rect.y>=0
                and rect.x+rect.width<=1600 and rect.y+rect.height<=900,
                'Exact native control has no valid onscreen extent')
        run([self.x, 'mousemove', '--sync', rect.x+rect.width//2, rect.y+rect.height//2, 'click', '1'])

    def screen_text(self, root=None):
        nodes = self.children(root) if root else self.nodes()
        return '\n'.join(self.label(n) for n in nodes)

    def choose(self, approve):
        self.button({'选择目录…'})
        dialog = self.wait('native directory chooser', lambda: self.named({'选择 Git 仓库目录'}, {'dialog', 'file chooser', 'frame'}))
        # A single accessible editable filename/path control, or the explicitly
        # labelled one; never type into an arbitrary focused application.
        def entry():
            edits = [n for n in self.children(dialog) if n.getState().contains(self.a.STATE_EDITABLE)
                     and n.getRoleName() in {'text', 'entry'} and n.getState().contains(self.a.STATE_ENABLED)]
            named = [n for n in edits if n.name in {'File name:', 'File name', 'Directory:', 'Directory', '文件名：', '目录：'}]
            candidates = named or edits
            require(len(candidates) <= 1, 'Ambiguous directory path edit')
            return candidates[0] if candidates else None
        field = self.wait('native directory path input', entry)
        require(field.queryComponent().grabFocus(), 'Cannot focus exact external directory input')
        self.wait('directory input focus', lambda: field.getState().contains(self.a.STATE_FOCUSED))
        run([self.x, 'key', '--clearmodifiers', 'ctrl+a'])
        run([self.x, 'type', '--clearmodifiers', '--', str(self.repo)])
        self.wait('exact path typed', lambda: str(self.repo) in self.label(field))
        run([self.x, 'key', '--clearmodifiers', 'Return'])
        prompt = self.wait('actual trust prompt', lambda: self.named({'确认可信仓库与程序'}, {'dialog', 'alert', 'frame'}))
        text = self.screen_text(prompt)
        require(str(self.repo) in text and str(self.git) in text and '禁止写入' in text, 'Trust prompt did not identify exact fixture/Git/read-only policy')
        self.button({'Yes', '是', '是(&Y)', '&Yes'} if approve else {'Cancel', '取消', '取消(&C)'}, prompt)
        self.wait('trust prompt closed', lambda: not self.named({'确认可信仓库与程序'}, {'dialog', 'alert', 'frame'}))
        self.steps.append('explicit fixture/Git trust approved' if approve else 'explicit fixture trust canceled')

    def core_identity(self):
        children = Path(f'/proc/{self.proc.pid}/task/{self.proc.pid}/children').read_text().split()
        exact = []
        for pid in children:
            try:
                if Path(f'/proc/{pid}/exe').resolve(strict=True) == PREFIX / CORE_REL:
                    exact.append(pid)
            except FileNotFoundError:
                pass
        return len(exact) == 1

    def window(self):
        raw = run([self.x, 'search', '--all', '--onlyvisible', '--pid', self.proc.pid, '--name', '^GitDock — Git Visual Workbench$'])
        ids = raw.splitlines()
        require(len(ids) == 1 and ids[0].isdigit(), 'Cannot identify unique visible native main window')
        wid = ids[0]
        require(run([self.x, 'getwindowpid', wid]) == str(self.proc.pid) and run([self.x, 'getwindowname', wid]) == TITLE,
                'Native window PID/title mismatch')
        return wid

    def screenshot(self, name):
        wid = self.window()
        path = self.scratch / name
        require(not path.exists(), 'Screenshot destination is not new')
        run([self.capture, '-window', wid, str(path)], timeout=20)
        w, h = png_dimensions(path)
        require(w >= 480 and h >= 260, 'Actual native window viewport too small')
        return {'name': name, 'sha256': digest(path), 'width': w, 'height': h, 'window_id': wid}

    def exercise(self):
        self.wait('visible fresh recent page', lambda: '尚无经过验证的记录。' in self.screen_text())
        require(self.repo.name not in self.screen_text(), 'Fresh preferences unexpectedly contain fixture')
        self.choose(False)
        self.wait('canceled recent page unchanged', lambda: '尚无经过验证的记录。' in self.screen_text())
        require(self.repo.name not in self.screen_text(), 'Canceled open persisted a recent record')
        self.choose(True)
        self.wait('actual opened fixture and branch', lambda: self.repo.name in self.screen_text() and 'main' in self.screen_text())
        self.wait('actual installed core child', self.core_identity)
        self.button({'▱  最近仓库'})
        self.wait('actual verified recent row', lambda: self.repo.name in self.screen_text() and '上次已验证' in self.screen_text() and str(self.repo) in self.screen_text())
        self.steps.append('verified recent row and selected actual repository path visible')
        return [self.screenshot('GD010-unsigned-external-pilot.png')]


def child(args, scratch, result):
    require(os.geteuid() != 0 and platform_linux(), 'Use an unprivileged native Linux runner')
    require(os.environ.get('DISPLAY') and os.environ.get('DBUS_SESSION_BUS_ADDRESS'), 'Private X11/session bus unavailable')
    require(os.environ.get('GITDOCK_EXTERNAL_UI_PILOT_PRIVATE') == str(scratch)
            and scratch.stat().st_uid == os.getuid() and stat.S_IMODE(scratch.stat().st_mode) == 0o700,
            'Worker must be started by the private-display outer runner')
    run([tool('dbus-update-activation-environment'), 'DISPLAY', 'XAUTHORITY'])
    installed, identity = verify_install(args, scratch)
    home = scratch / 'fixture-home'; home.mkdir(mode=0o700)
    dirs = {k: home / v for k, v in [('XDG_CONFIG_HOME', 'config'), ('XDG_CACHE_HOME', 'cache'), ('XDG_DATA_HOME', 'data'), ('XDG_RUNTIME_DIR', 'runtime')]}
    for p in dirs.values(): p.mkdir(mode=0o700)
    repo = scratch / 'GD010 disposable repository'; repo.mkdir()
    env = {k: os.environ[k] for k in ['DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS'] if k in os.environ}
    env.update({k: str(v) for k, v in dirs.items()})
    env.update({'HOME': str(home), 'PATH': str(args.git.parent) + ':/usr/bin:/bin', 'LANG': 'C.UTF-8', 'LC_ALL': 'C.UTF-8',
                'QT_QPA_PLATFORM': 'xcb', 'QT_LINUX_ACCESSIBILITY_ALWAYS_ON': '1',
                'GIT_CONFIG_NOSYSTEM': '1', 'GIT_CONFIG_GLOBAL': '/dev/null', 'GIT_OPTIONAL_LOCKS': '0'})
    def git(*words): return run([args.git, '-C', repo, '-c', 'maintenance.auto=false', '-c', 'gc.auto=0', *words], env=env)
    git('init', '-q', '--template=', '-b', 'main', '--object-format=sha1')
    (repo/'fixture.txt').write_text('external pilot fixture\n', encoding='utf-8')
    git('add', 'fixture.txt')
    git('-c', 'user.name=External Pilot', '-c', 'user.email=pilot@example.invalid', '-c', 'commit.gpgsign=false', 'commit', '-qm', 'GD010 fixture')
    before = inventory(repo)
    app = PREFIX / APP_REL
    require(Path(shutil.which('git', path=env['PATH'])).resolve() == args.git, 'Executable discovery would select a different Git')
    # No test argv, QSettings seeding, injected plugin or internal driver.
    with (scratch/'app.log').open('wb') as log, (scratch/'wm.log').open('wb') as wm_log:
        wm = subprocess.Popen([tool('openbox'), '--sm-disable'], env=env, cwd=home, stdin=subprocess.DEVNULL, stdout=wm_log, stderr=wm_log, start_new_session=True)
        proc = subprocess.Popen([str(app)], cwd=home, env=env, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
        try:
            require(Path(f'/proc/{proc.pid}/exe').resolve(strict=True) == app, 'Actual launched executable differs from installed path')
            driver = Driver(proc, repo, args.git, scratch)
            screenshots = driver.exercise()
            require(inventory(repo) == before, 'Read-only fixture source bytes, names or modes changed')
            # Real X11 window-manager keyboard close (WM_DELETE), not XDestroyWindow
            # or privileged in-process quit. Confirm focus on the PID-bound window.
            require(wm.poll() is None, 'Private native window manager unavailable')
            wid=driver.window()
            run([driver.x, 'windowactivate', '--sync', wid])
            require(run([driver.x, 'getactivewindow']) == wid, 'Cannot focus actual installed main window')
            run([driver.x, 'key', '--clearmodifiers', 'alt+F4'])
            require(proc.wait(timeout=15) == 0, 'Application did not exit normally')
            require(inventory(repo) == before and inventory(PREFIX) == installed, 'Source or installed bytes changed after close')
            require(digest(args.package) == args.package_sha256 and digest(args.git) == identity['approved_git_sha256'], 'Package or approved Git identity changed')
            result.update(identity, outcome='observed_unsigned_partial_pilot', source_before_sha256=inventory_digest(before),
                          source_after_sha256=inventory_digest(inventory(repo)), source_unchanged=True, steps=driver.steps, screenshots=screenshots)
        finally:
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                try: proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(proc.pid, signal.SIGKILL); proc.wait(timeout=5)
            if wm.poll() is None:
                os.killpg(wm.pid, signal.SIGTERM)
                try: wm.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(wm.pid, signal.SIGKILL); wm.wait(timeout=5)
            after=inventory(repo)
            result.update(source_before_sha256=inventory_digest(before), source_after_sha256=inventory_digest(after), source_unchanged=before==after)
            require(before==after, 'Read-only source fixture changed during external pilot')


def platform_linux():
    return sys.platform.startswith('linux') and Path('/proc/self/exe').exists()


def parse(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--package', type=Path, required=True)
    p.add_argument('--package-sha256', required=True)
    p.add_argument('--candidate', required=True)
    p.add_argument('--git', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True, help='new independent output directory')
    p.add_argument('--_worker', type=Path, help=argparse.SUPPRESS)
    return p.parse_args(argv)


def main():
    args = parse()
    result = {'schema': 'gitdock-unsigned-external-native-ui-pilot-v1', 'scope': 'GD010 ordinary recent/open and canceled trust subset',
              'formal_acceptance': False, 'signed_evidence': False, 'outcome': 'not_completed', 'candidate': args.candidate,
              'package_sha256': args.package_sha256, 'screenshots': []}
    if args._worker:
        try:
            child(args, args._worker, result)
        except Exception as e:
            result.update(outcome='not_completed', screenshots=[])
            result['failure'] = f'{type(e).__name__}: {str(e)[:500]}'
        (args._worker/'result.json').write_text(json.dumps(result, indent=2, ensure_ascii=False)+'\n', encoding='utf-8')
        return 0 if result['outcome'] == 'observed_unsigned_partial_pilot' else 1
    # The outer runner always creates an isolated X display and new session
    # bus. Never attach to the user's existing desktop or settings.
    require(platform_linux() and os.geteuid() != 0, 'Unprivileged disposable native Linux runner required')
    out = args.output
    require(out.is_absolute() and out.parent.resolve() == out.parent and not out.exists() and not out.is_symlink()
            and not out.is_relative_to(PREFIX), 'Select a new absolute output directory outside the package')
    out.mkdir(mode=0o700)
    try:
        with tempfile.TemporaryDirectory(prefix='gd010-native-pilot-') as temp:
            scratch=Path(temp)
            env={'PATH':'/usr/bin:/bin', 'HOME':temp, 'LANG':'C.UTF-8', 'LC_ALL':'C.UTF-8', 'GITDOCK_EXTERNAL_UI_PILOT_PRIVATE':temp}
            tools=[tool('dbus-run-session'), tool('xvfb-run'), tool('Xvfb'), tool('xdotool'), tool('import'), tool('xauth'), tool('openbox'), tool('dbus-update-activation-environment')]
            cmd=[tools[0], '--', tools[1], '-a', '-s', '-screen 0 1600x900x24 -nolisten tcp', '/usr/bin/python3', str(Path(__file__).resolve()),
                 '--package', str(args.package), '--package-sha256', args.package_sha256, '--candidate', args.candidate, '--git', str(args.git), '--output', str(out), '--_worker', temp]
            proc=subprocess.Popen(cmd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
            try: proc.communicate(timeout=240)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid,signal.SIGTERM)
                try: proc.communicate(timeout=5)
                except subprocess.TimeoutExpired: os.killpg(proc.pid,signal.SIGKILL); proc.communicate(timeout=5)
                raise PilotError('Private external native session timed out')
            if (scratch/'result.json').is_file():
                result=json.loads((scratch/'result.json').read_text(encoding='utf-8'))
            require(proc.returncode==0 and result['outcome']=='observed_unsigned_partial_pilot', result.get('failure', 'External native driver failed or unavailable'))
            for shot in result['screenshots']:
                source=scratch/shot['name']
                require(source.parent==scratch and digest(source)==shot['sha256'], 'Staged native screenshot hash mismatch')
                with (out/source.name).open('xb') as file, source.open('rb') as incoming: shutil.copyfileobj(incoming,file)
    except Exception as e:
        result.update(outcome='not_completed', screenshots=[], failure=f'{type(e).__name__}: {str(e)[:500]}')
        # A failure is never published alongside a completed screenshot.
        for p in out.glob('GD010-unsigned-external-pilot.png'): p.unlink()
    with (out/'pilot-diagnostic.json').open('x', encoding='utf-8') as f: json.dump(result, f, indent=2, ensure_ascii=False); f.write('\n')
    print(result['outcome'])
    return 0 if result['outcome']=='observed_unsigned_partial_pilot' else 1

if __name__=='__main__':
    try: sys.exit(main())
    except (PilotError, OSError, subprocess.SubprocessError) as e:
        print(f'not completed: {e}', file=sys.stderr); sys.exit(1)
