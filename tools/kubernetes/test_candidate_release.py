"""Exercise preservation, service-failure rollback and interrupted-release guards."""
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'server-host'))
import receive_release as files
import release_transaction as release
from release_server import LimitedBody


class CandidateReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        base = Path(self.temp.name)
        self.root, self.state, self.public, self.runner, self.stage = [base / n for n in
            ('root', 'state', 'public', 'runner', 'stage')]
        for path in (self.root, self.state, self.public, self.runner, self.stage):
            path.mkdir()
        self.write(self.root, 'bin/savsoul', 'old binary')
        self.write(self.root, 'assets/room.json', 'live wizard edits')
        self.write(self.root, 'data/accounts.json', 'private players')
        self.write(self.root, 'tools/intermud/gateway.yaml', 'instance gateway')
        self.write(self.public, 'index.html', 'old website')
        self.old = {'revision': 'a' * 40, 'version': '1.0.0', 'files': {
            'bin/savsoul': files.digest(self.root / 'bin/savsoul'),
            'assets/room.json': 'previous authored hash'}}
        files.write_journal(self.state / 'current.json', self.old)
        for name, value in {'bin/savsoul': 'new binary', 'assets/room.json': 'repository room',
                            'tools/intermud/gateway.yaml': 'repository default',
                            'public/index.html': 'new website', 'public/new/page.html': 'new page'}.items():
            self.write(self.stage, name, value)
        self.new = {'revision': 'b' * 40, 'version': '1.0.1', 'files': {
            str(p.relative_to(self.stage)): files.digest(p) for p in self.stage.rglob('*') if p.is_file()}}
        self.tx = release.Transaction(self.root, self.state, self.public, self.runner)
        for target in ('validate', 'confirm_running', 'copyover', 'wait_services'):
            mock = patch.object(self.tx, target).start()
            setattr(self, target, mock)
        self.stop = patch.object(release, 'stop_service').start()
        patch.object(release, 'stop_editor').start()
        patch.object(files, 'PUBLIC_MAP', self.public / 'map.xml').start()
        self.addCleanup(patch.stopall)

    @staticmethod
    def write(root, name, text):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def test_preserves_private_and_live_authored_state_and_is_idempotent(self):
        self.tx.execute(self.stage, self.new)
        self.assertEqual((self.root / 'data/accounts.json').read_text(), 'private players')
        self.assertEqual((self.root / 'assets/room.json').read_text(), 'live wizard edits')
        self.assertEqual((self.root / 'tools/intermud/gateway.yaml').read_text(), 'instance gateway')
        self.assertEqual((self.public / 'new/page.html').stat().st_mode & 0o777, 0o640)
        self.assertEqual((self.public / 'new').stat().st_mode & 0o777, 0o750)
        self.assertTrue(self.tx.execute(self.stage, self.new)['already_applied'])
        self.copyover.assert_called_once()
        self.assertFalse((self.state / 'active.json').exists())

    def test_failed_editor_recovery_rolls_back_binary_website_and_receipt(self):
        self.wait_services.side_effect = [RuntimeError('bad editor'), None]
        with self.assertRaisesRegex(RuntimeError, 'bad editor'):
            self.tx.execute(self.stage, self.new)
        self.assertEqual((self.root / 'bin/savsoul').read_text(), 'old binary')
        self.assertEqual((self.public / 'index.html').read_text(), 'old website')
        self.assertFalse((self.public / 'new/page.html').exists())
        self.assertEqual(self.tx.baseline(), self.old)
        self.assertEqual(self.copyover.call_count, 2)
        self.assertFalse((self.runner / 'release-in-progress').exists())

    def test_failed_rollback_retains_freeze_and_blocks_next_release(self):
        self.copyover.side_effect = RuntimeError('game unavailable')
        with self.assertRaisesRegex(RuntimeError, 'game unavailable'):
            self.tx.execute(self.stage, self.new)
        self.assertTrue((self.state / 'active.json').exists())
        self.assertTrue((self.runner / 'release-in-progress').exists())
        self.assertTrue((self.runner / 'editor-save-block').exists())
        with self.assertRaisesRegex(RuntimeError, 'unfinished release'):
            self.tx.execute(self.stage, self.new)

    def test_save_block_stays_until_supporting_services_are_verified(self):
        def verify():
            self.assertFalse((self.runner / 'release-in-progress').exists())
            self.assertTrue((self.runner / 'editor-save-block').exists())
        self.wait_services.side_effect = verify
        self.tx.execute(self.stage, self.new)
        self.assertFalse((self.runner / 'editor-save-block').exists())

    def test_unfinished_editor_copyover_refuses_release_before_mutation(self):
        (self.runner / 'editor-copyover-pending').write_text('{"pid":123}')
        with self.assertRaisesRegex(RuntimeError, 'unfinished editor copyover'):
            self.tx.execute(self.stage, self.new)
        self.assertEqual((self.root / 'bin/savsoul').read_text(), 'old binary')
        self.assertFalse((self.state / 'active.json').exists())

    def test_omitted_public_file_is_removed_then_restored(self):
        self.write(self.public, 'retired.html', 'old page')
        self.write(self.public, 'mudlet/savsoul.xml', 'client package')
        self.old['files']['public/retired.html'] = files.digest(self.public / 'retired.html')
        files.write_journal(self.state / 'current.json', self.old)
        real = self.tx.restore_public

        def wrapped(backup):
            self.assertFalse((self.public / 'retired.html').exists())
            self.assertEqual((self.public / 'mudlet/savsoul.xml').read_text(), 'client package')
            real(backup)

        self.tx.restore_public = wrapped
        self.wait_services.side_effect = [RuntimeError('bad editor'), None]
        with self.assertRaisesRegex(RuntimeError, 'bad editor'):
            self.tx.execute(self.stage, self.new)
        self.assertEqual((self.public / 'retired.html').read_text(), 'old page')
        self.assertEqual((self.public / 'mudlet/savsoul.xml').read_text(), 'client package')

    def test_file_replaced_by_directory_rolls_back_and_keeps_untracked(self):
        self.write(self.public, 'guide', 'original guide')
        self.write(self.public, 'kept/local.txt', 'leave me')
        self.old['files']['public/guide'] = files.digest(self.public / 'guide')
        files.write_journal(self.state / 'current.json', self.old)
        self.write(self.stage, 'public/guide/index.html', 'index')
        self.write(self.stage, 'public/guide/sub/note.html', 'note')
        self.new['files'] = {
            str(p.relative_to(self.stage)): files.digest(p) for p in self.stage.rglob('*') if p.is_file()}
        self.wait_services.side_effect = RuntimeError('services down')
        with self.assertRaisesRegex(RuntimeError, 'services down'):
            self.tx.execute(self.stage, self.new)
        self.assertTrue((self.public / 'guide').is_file())
        self.assertEqual((self.public / 'guide').read_text(), 'original guide')
        self.assertFalse((self.public / 'guide' / 'index.html').exists())
        self.assertEqual((self.public / 'kept' / 'local.txt').read_text(), 'leave me')

    def _manifest(self, stage, revision, version):
        return {'revision': revision, 'version': version, 'files': {
            str(p.relative_to(stage)): files.digest(p) for p in stage.rglob('*') if p.is_file()}}

    def test_file_and_directory_swap_commits_then_rolls_back_with_dir_mode(self):
        self.write(self.public, 'guide', 'original guide')
        self.old['files']['public/guide'] = files.digest(self.public / 'guide')
        files.write_journal(self.state / 'current.json', self.old)
        self.write(self.stage, 'public/guide/index.html', 'release one index')
        release_one = self._manifest(self.stage, 'c' * 40, '1.0.2')

        calls = {'n': 0}

        def wait_services():
            calls['n'] += 1
            if calls['n'] == 2:
                guide = self.public / 'guide'
                self.assertTrue(guide.is_file())
                self.assertEqual(guide.read_text(), 'release two guide')
                raise RuntimeError('services down')

        self.wait_services.side_effect = wait_services
        self.tx.execute(self.stage, release_one)
        self.assertEqual((self.public / 'guide' / 'index.html').read_text(), 'release one index')
        self.assertEqual((self.public / 'guide').stat().st_mode & 0o777, 0o750)
        index = self.stage / 'public' / 'guide' / 'index.html'
        index.unlink()
        index.parent.rmdir()
        self.write(self.stage, 'public/guide', 'release two guide')
        release_two = self._manifest(self.stage, 'd' * 40, '1.0.3')
        with self.assertRaisesRegex(RuntimeError, 'services down'):
            self.tx.execute(self.stage, release_two)
        restored = self.public / 'guide' / 'index.html'
        self.assertTrue(restored.is_file())
        self.assertEqual(restored.read_text(), 'release one index')
        self.assertEqual(restored.parent.stat().st_mode & 0o777, 0o750)

    def test_restore_public_replay_is_idempotent_for_both_swap_directions(self):
        self.write(self.public, 'guide', 'original guide')
        self.old['files']['public/guide'] = files.digest(self.public / 'guide')
        files.write_journal(self.state / 'current.json', self.old)
        self.write(self.stage, 'public/guide/index.html', 'release one index')
        release_one = self._manifest(self.stage, 'c' * 40, '1.0.2')
        backups = []
        real = self.tx.restore_public

        def wrapped(backup):
            real(backup)
            backups.append(backup)

        self.tx.restore_public = wrapped
        self.wait_services.side_effect = [RuntimeError('services down'), None]
        with self.assertRaisesRegex(RuntimeError, 'services down'):
            self.tx.execute(self.stage, release_one)
        self.assertTrue((self.public / 'guide').is_file())
        self.assertEqual((self.public / 'guide').read_text(), 'original guide')
        real(backups[-1])
        self.assertTrue((self.public / 'guide').is_file())
        self.assertEqual((self.public / 'guide').read_text(), 'original guide')

        self.wait_services.side_effect = None
        self.tx.execute(self.stage, release_one)
        self.assertTrue((self.public / 'guide' / 'index.html').is_file())
        index = self.stage / 'public' / 'guide' / 'index.html'
        index.unlink()
        index.parent.rmdir()
        self.write(self.stage, 'public/guide', 'release two guide')
        release_two = self._manifest(self.stage, 'd' * 40, '1.0.3')
        self.wait_services.side_effect = [RuntimeError('services down'), None]
        with self.assertRaisesRegex(RuntimeError, 'services down'):
            self.tx.execute(self.stage, release_two)
        self.assertTrue((self.public / 'guide').is_dir())
        self.assertEqual((self.public / 'guide' / 'index.html').read_text(), 'release one index')
        self.assertEqual((self.public / 'guide').stat().st_mode & 0o777, 0o750)
        real(backups[-1])
        self.assertTrue((self.public / 'guide').is_dir())
        self.assertEqual((self.public / 'guide' / 'index.html').read_text(), 'release one index')

    def test_publishes_mapper_package_without_touching_map(self):
        self.write(self.public, 'mudlet/savsoul.xml', 'client package')
        self.write(self.stage, 'public/mudlet/SavsoulMapper.mpackage', 'mapper package')
        self.new = self._manifest(self.stage, 'b' * 40, '1.0.1')
        package = self.public / 'mudlet' / 'SavsoulMapper.mpackage'
        self.wait_services.side_effect = [RuntimeError('bad editor'), None]
        with self.assertRaisesRegex(RuntimeError, 'bad editor'):
            self.tx.execute(self.stage, self.new)
        self.assertFalse(package.exists())
        self.assertEqual((self.public / 'mudlet/savsoul.xml').read_text(), 'client package')
        self.wait_services.side_effect = None
        self.tx.execute(self.stage, self.new)
        self.assertEqual(package.read_text(), 'mapper package')
        self.assertEqual(package.stat().st_mode & 0o777, 0o640)
        self.assertEqual((self.public / 'mudlet/savsoul.xml').read_text(), 'client package')

    def test_removed_bridge_module_requires_restart(self):
        self.write(self.root, 'tools/web-terminal/obsolete.py', 'old module')
        self.old['files']['tools/web-terminal/obsolete.py'] = files.digest(
            self.root / 'tools/web-terminal/obsolete.py')
        files.write_journal(self.state / 'current.json', self.old)
        self.tx.execute(self.stage, self.new)
        self.stop.assert_called_with(self.root, 'tools/web-terminal/bridge.py')
        self.assertFalse((self.root / 'tools/web-terminal/obsolete.py').exists())

    def test_body_is_bounded_and_rejects_early_disconnect(self):
        body = LimitedBody(io.BytesIO(b'abcdef'), 3)
        self.assertEqual(body.read(100), b'abc')
        self.assertEqual(body.read(), b'')
        with self.assertRaisesRegex(ValueError, 'ended early'):
            LimitedBody(io.BytesIO(), 2).read()

    def test_restart_refreezes_crash_during_support_readiness(self):
        files.write_journal(self.state / 'active.json', {'revision': self.new['revision']})
        self.assertFalse((self.runner / 'release-in-progress').exists())
        self.tx.recover_startup()
        self.assertTrue((self.runner / 'release-in-progress').exists())
        self.assertTrue((self.runner / 'editor-save-block').exists())
        with self.assertRaisesRegex(RuntimeError, 'unfinished release'):
            self.tx.execute(self.stage, self.new)


if __name__ == '__main__':
    unittest.main()
