import importlib.util
import io
import os
import stat
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch


SCRIPT = Path(__file__).resolve().parents[1] / "run-cargo-packager.py"
SPEC = importlib.util.spec_from_file_location("cargo_packager_retry", SCRIPT)
packager = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(packager)


class CargoPackagerRetryTests(unittest.TestCase):
    def test_reads_colored_packager_error_from_combined_output(self):
        error = "ERROR https://github.com/tauri-apps/tool: status code 504"
        process = unittest.mock.Mock()
        process.stdout = io.StringIO(f"building\n\x1b[31m{error}\x1b[0m\n")
        process.wait.return_value = 1
        with patch.object(packager.subprocess, "Popen", return_value=process):
            self.assertEqual(packager.execute(["--formats", "nsis"]), (1, error))

    def test_retries_known_transient_download_then_succeeds(self):
        failure = "ERROR https://github.com/tauri-apps/binary-releases/releases/download/test: status code 504"
        with patch.object(packager, "execute", side_effect=[(1, failure), (0, "")]) as execute, \
                patch.object(packager.time, "sleep"):
            self.assertEqual(packager.run(["--formats", "appimage"]), 0)
            self.assertEqual(execute.call_count, 2)

    def test_other_errors_are_not_retried(self):
        for failure in (
            "ERROR signing failed",
            "ERROR https://github.com/tauri-apps/binary-releases/releases/download/test: status code 404",
            "ERROR https://example.invalid/tool: status code 504",
        ):
            with self.subTest(failure=failure), patch.object(
                packager, "execute", return_value=(1, failure),
            ) as execute, patch.object(packager.time, "sleep") as sleep:
                self.assertEqual(packager.run(["--formats", "nsis"]), 1)
                self.assertEqual(execute.call_count, 1)
                sleep.assert_not_called()

    def test_persistent_download_failure_is_reported(self):
        failure = "ERROR https://github.com/linuxdeploy/tool: status code 503"
        with patch.object(packager, "execute", return_value=(7, failure)) as execute, \
                patch.object(packager.time, "sleep"):
            self.assertEqual(packager.run([]), 7)
            self.assertEqual(execute.call_count, len(packager.DELAYS) + 1)

    def test_each_download_has_its_own_bounded_retry_budget(self):
        first = "ERROR https://github.com/tauri-apps/AppRun: status code 504"
        second = "ERROR https://github.com/tauri-apps/linuxdeploy: status code 504"
        failures = [(1, first)] * len(packager.DELAYS) + [(1, second)] * 2 + [(0, "")]
        with patch.object(packager, "execute", side_effect=failures), \
                patch.object(packager.time, "sleep") as sleep:
            self.assertEqual(packager.run([]), 0)
            self.assertEqual([call.args[0] for call in sleep.call_args_list], [5, 15, 30, 60, 120, 5, 15])

    def test_total_retries_are_bounded_across_different_downloads(self):
        failures = [
            (1, f"ERROR https://github.com/tauri-apps/tool-{index}: status code 504")
            for index in range(4)
        ]
        with patch.object(packager, "MAX_TOTAL_RETRIES", 3), \
                patch.object(packager, "execute", side_effect=failures) as execute, \
                patch.object(packager.time, "sleep"):
            self.assertEqual(packager.run([]), 1)
            self.assertEqual(execute.call_count, 4)


@unittest.skipUnless(os.name == "posix", "repair uses Linux/POSIX file descriptors")
class AppRunPermissionRepairTests(unittest.TestCase):
    ERROR = "[appimage/stderr] ::error::/build/festerm.AppDir/AppRun"
    PROBLEM = ("[appimage/stderr]        Problem: this program/script has mode 0744 "
               "(rwxr--r--), so some users cannot execute it. It needs at least mode 0755")

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.cache = Path(self.temporary.name)
        self.cache.chmod(0o700)
        self.tools = self.cache / ".cargo-packager" / "AppImage"
        self.tools.mkdir(parents=True, mode=0o700)
        self.launcher = self.tools / "AppRun-x86_64"
        self.launcher.write_bytes(b"launcher bytes remain exact\x00\xff")
        self.launcher.chmod(0o744)
        self.enter_context(patch.dict(os.environ, {"XDG_CACHE_HOME": str(self.cache)}))
        self.enter_context(patch.object(packager.sys, "platform", "linux"))
        self.enter_context(patch.object(packager.platform, "machine", return_value="x86_64"))

    def enter_context(self, context):
        value = context.__enter__()
        self.addCleanup(context.__exit__, None, None, None)
        return value

    def execute_output(self, output):
        process = unittest.mock.Mock()
        process.stdout = io.StringIO(output)
        process.wait.return_value = 1
        with patch.object(packager.subprocess, "Popen", return_value=process), \
                patch("sys.stdout", new=io.StringIO()):
            return packager.execute(["--formats", "appimage"])

    def test_only_exact_adjacent_app_specific_diagnostic_is_recognized(self):
        for mode in ("0744", "0764"):
            with self.subTest(mode=mode):
                self.assertEqual(self.execute_output(self.ERROR + "\n" +
                    self.PROBLEM.replace("0744", mode) + "\nERROR build failed\n"),
                    (1, packager.APPRUN_MODE_FAILURE))
        for output in (
            self.PROBLEM, self.ERROR,
            self.ERROR.replace("festerm.AppDir", "other.AppDir") + "\n" + self.PROBLEM,
            self.ERROR.replace("festerm.AppDir", "otherfesterm.AppDir") + "\n" + self.PROBLEM,
            self.ERROR + "\n" + self.PROBLEM.replace("It needs at least mode 0755", "Unrelated permission warning"),
            self.ERROR + "\nintervening output\n" + self.PROBLEM,
            self.ERROR + "\n" + self.PROBLEM.replace("0744", "0700"),
            self.ERROR + "\n" + self.PROBLEM.replace("Problem:", "Warning:"),
        ):
            with self.subTest(output=output):
                self.assertNotEqual(self.execute_output(output)[1], packager.APPRUN_MODE_FAILURE)

    def test_repairs_only_known_modes_without_changing_bytes(self):
        original = self.launcher.read_bytes()
        for mode in (0o744, 0o764):
            self.launcher.chmod(mode)
            self.assertTrue(packager.repair_apprun_cache())
            self.assertEqual(stat.S_IMODE(self.launcher.stat().st_mode), 0o755)
            self.assertEqual(self.launcher.read_bytes(), original)
        for mode in (0o700, 0o755, 0o777, 0o4744):
            self.launcher.chmod(mode)
            self.assertFalse(packager.repair_apprun_cache())
            self.assertEqual(stat.S_IMODE(self.launcher.stat().st_mode), mode)

    def test_refuses_symlink_file_and_cache_directory(self):
        target = self.cache / "untouched"
        target.write_bytes(b"unchanged")
        target.chmod(0o744)
        self.launcher.unlink()
        self.launcher.symlink_to(target)
        self.assertFalse(packager.repair_apprun_cache())
        self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o744)
        self.launcher.unlink()
        self.tools.rmdir()
        self.tools.symlink_to(self.cache, target_is_directory=True)
        self.assertFalse(packager.repair_apprun_cache())

    def test_refuses_writable_directories_wrong_owner_and_hardlinks(self):
        for directory in (self.cache, self.tools.parent, self.tools):
            directory.chmod(0o770)
            self.assertFalse(packager.repair_apprun_cache())
            directory.chmod(0o700)
        with patch.object(packager.os, "getuid", return_value=os.getuid() + 1):
            self.assertFalse(packager.repair_apprun_cache())
        real_fstat = os.fstat
        def foreign_file_owner(descriptor):
            info = real_fstat(descriptor)
            if stat.S_ISREG(info.st_mode):
                fields = list(info)
                fields[4] += 1
                return os.stat_result(fields)
            return info
        with patch.object(packager.os, "fstat", side_effect=foreign_file_owner):
            self.assertFalse(packager.repair_apprun_cache())
        os.link(self.launcher, self.cache / "alias")
        self.assertFalse(packager.repair_apprun_cache())
        self.assertEqual(stat.S_IMODE(self.launcher.stat().st_mode), 0o744)

    def test_aarch64_uses_only_its_known_launcher_name(self):
        arm = self.launcher.with_name("AppRun-aarch64")
        arm.write_bytes(self.launcher.read_bytes())
        arm.chmod(0o764)
        with patch.object(packager.platform, "machine", return_value="aarch64"):
            self.assertTrue(packager.repair_apprun_cache())
        self.assertEqual(stat.S_IMODE(arm.stat().st_mode), 0o755)
        self.assertEqual(stat.S_IMODE(self.launcher.stat().st_mode), 0o744)

    def test_retry_is_once_and_only_after_diagnosis_for_linux_appimage(self):
        failures = [(9, packager.APPRUN_MODE_FAILURE)] * 3
        with patch.object(packager, "execute", side_effect=failures) as execute:
            self.assertEqual(packager.run(["--formats", "appimage"]), 9)
            self.assertEqual(execute.call_count, 2)
        for arguments in ([], ["--formats", "deb"], ["--formats", "nsis"]):
            self.launcher.chmod(0o744)
            with patch.object(packager, "execute", return_value=failures[0]) as execute:
                self.assertEqual(packager.run(arguments), 9)
                self.assertEqual(execute.call_count, 1)
                self.assertEqual(stat.S_IMODE(self.launcher.stat().st_mode), 0o744)
        with patch.object(packager.sys, "platform", "darwin"), \
                patch.object(packager, "execute", return_value=failures[0]) as execute:
            self.assertEqual(packager.run(["--formats=appimage"]), 9)
            self.assertEqual(execute.call_count, 1)

    def test_no_repair_means_no_retry_and_unrelated_failure_never_changes_cache(self):
        for failure in (packager.APPRUN_MODE_FAILURE, "ERROR signing failed"):
            self.launcher.chmod(0o700 if failure == packager.APPRUN_MODE_FAILURE else 0o744)
            before = self.launcher.stat().st_mode
            with patch.object(packager, "execute", return_value=(7, failure)) as execute:
                self.assertEqual(packager.run(["--formats", "appimage"]), 7)
                self.assertEqual(execute.call_count, 1)
            self.assertEqual(self.launcher.stat().st_mode, before)


if __name__ == "__main__":
    unittest.main()
