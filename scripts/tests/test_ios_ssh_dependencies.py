"""Portable checks of the iOS graph gate, without a Rust or Apple toolchain."""

import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location("ios_ssh_build", ROOT / "scripts/build-ios-spike.py")
build = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(build)


class IosSshDependencyTests(unittest.TestCase):
    def test_native_document_smoke_is_an_explicit_simulator_build_feature(self):
        for live, smoke, expected in (
            (False, False, None),
            (True, False, "live-ssh"),
            (False, True, "native-document-smoke"),
            (True, True, "live-ssh,native-document-smoke"),
        ):
            arguments = ["build"]
            if live:
                arguments.append("--live-ssh")
            if smoke:
                arguments.append("--native-document-smoke")
            with self.subTest(live=live, smoke=smoke), tempfile.TemporaryDirectory() as temporary, \
                    patch.object(build, "ROOT", Path(temporary)), \
                    patch.object(build.sys, "argv", arguments), \
                    patch.object(build.platform, "system", return_value="Darwin"), \
                    patch.object(build.platform, "machine", return_value="arm64"), \
                    patch.object(build, "check_dependencies"), \
                    patch.object(build.shutil, "copy2"), \
                    patch.object(build.shutil, "make_archive"), \
                    patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, "/sdk")) as run:
                self.assertEqual(build.main(), 0)
                cargo = next(call.args for call in run.call_args_list
                             if call.args[:2] == ("cargo", "build"))
                if expected is None:
                    self.assertNotIn("--features", cargo)
                else:
                    self.assertEqual(cargo[cargo.index("--features") + 1], expected)

    def test_only_live_bundle_declares_local_network_use_for_selected_ssh_hosts(self):
        self.assertNotIn("NSLocalNetworkUsageDescription", build.bundle_info())
        self.assertIn("SSH hosts you choose", build.bundle_info(True)["NSLocalNetworkUsageDescription"])
        self.assertEqual(build.bundle_info(True)["BGTaskSchedulerPermittedIdentifiers"],
                         ["org.festerm.mobile-spike.file-transfer.*"])

    def test_bundle_declares_face_id_usage_for_app_lock(self):
        self.assertIn("Face ID", build.bundle_info()["NSFaceIDUsageDescription"])
        self.assertIn("NSFaceIDUsageDescription", build.bundle_info(True))

    def test_bundle_declares_explicit_on_device_dictation_permissions(self):
        for live in (False, True):
            info = build.bundle_info(live)
            self.assertIn("on-device dictation", info["NSMicrophoneUsageDescription"])
            self.assertIn("not saved or sent", info["NSMicrophoneUsageDescription"])
            self.assertIn("review", info["NSSpeechRecognitionUsageDescription"])

    def test_live_feature_graph_is_checked_for_both_mobile_targets(self):
        with patch.object(build.sys, "argv", ["build", "--check-dependencies", "--live-ssh"]), \
                patch.object(build, "check_dependencies") as check:
            self.assertEqual(build.main(), 0)
        self.assertEqual([call.args for call in check.call_args_list], [
            ("aarch64-apple-ios",), ("aarch64-apple-ios", "festerm-ssh"), ("aarch64-apple-ios", "festerm-mobile-profiles"), ("aarch64-apple-ios", "festerm-sftp"),
            ("aarch64-apple-ios", "festerm-ios-lock"), ("aarch64-apple-ios", "festerm-mobile-docs"), ("aarch64-apple-ios", "festerm-host-setup"),
            ("aarch64-apple-ios", "festerm-tunnel-client"), ("aarch64-apple-ios", "festerm-tunnel-bridge", False, True), ("aarch64-apple-ios", "festerm-mobile-tunnels"),
            ("aarch64-apple-ios", "festerm-mobile", True),
            ("aarch64-apple-ios-sim",), ("aarch64-apple-ios-sim", "festerm-ssh"), ("aarch64-apple-ios-sim", "festerm-mobile-profiles"), ("aarch64-apple-ios-sim", "festerm-sftp"),
            ("aarch64-apple-ios-sim", "festerm-ios-lock"), ("aarch64-apple-ios-sim", "festerm-mobile-docs"), ("aarch64-apple-ios-sim", "festerm-host-setup"),
            ("aarch64-apple-ios-sim", "festerm-tunnel-client"), ("aarch64-apple-ios-sim", "festerm-tunnel-bridge", False, True), ("aarch64-apple-ios-sim", "festerm-mobile-tunnels"),
            ("aarch64-apple-ios-sim", "festerm-mobile", True),
        ])

    def test_host_client_simulator_build_checks_and_records_the_selected_graph(self):
        with tempfile.TemporaryDirectory() as temporary, \
                patch.object(build, "ROOT", Path(temporary)), \
                patch.object(build.sys, "argv", ["build", "--host-clients"]), \
                patch.object(build.platform, "system", return_value="Darwin"), \
                patch.object(build.platform, "machine", return_value="arm64"), \
                patch.object(build, "check_dependencies") as graph, \
                patch.object(build.shutil, "copy2"), \
                patch.object(build.shutil, "make_archive"), \
                patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, "/sdk")) as run:
            self.assertEqual(build.main(), 0)
            graph.assert_called_once_with("aarch64-apple-ios-sim", live_ssh=False, host_clients=True)
            cargo = next(call.args for call in run.call_args_list if call.args[:2] == ("cargo", "build"))
            self.assertEqual(cargo[cargo.index("--features") + 1], "host-clients")
            receipt = json.loads((Path(temporary) / "target/ios-spike-hosts/build-receipt.json").read_text())
            self.assertEqual(receipt["cargo_features"], ["host-clients"])
            self.assertEqual(receipt["native_validation"], "not-run")

    def test_simulator_build_uses_one_target_directory_without_moving_the_source_root(self):
        for explicit_target in (False, True):
            with self.subTest(explicit_target=explicit_target), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary).resolve() / "source"
                shared = root.parent / "shared-target"
                target_dir = shared if explicit_target else root / "target"
                arguments = ["build", "--host-clients"]
                if explicit_target:
                    arguments += ["--target-dir", str(root / ".." / shared.name)]
                with patch.object(build, "ROOT", root), \
                        patch.object(build.sys, "argv", arguments), \
                        patch.dict(build.os.environ, {"CARGO_TARGET_DIR": str(root.parent / "ignored")}), \
                        patch.object(build.platform, "system", return_value="Darwin"), \
                        patch.object(build.platform, "machine", return_value="arm64"), \
                        patch.object(build, "check_dependencies"), \
                        patch.object(build.shutil, "copy2") as copy, \
                        patch.object(build.shutil, "make_archive") as archive, \
                        patch.object(build.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, "/sdk")) as run:
                    self.assertEqual(build.main(), 0)

                cargo = next(call for call in run.call_args_list if call.args[0][:2] == ("cargo", "build"))
                command = cargo.args[0]
                self.assertEqual(cargo.kwargs["cwd"], root)
                self.assertEqual(command[command.index("--target-dir") + 1], str(target_dir))
                entitlements = target_dir / "festerm-simulator.entitlements"
                self.assertTrue(entitlements.is_file())
                rustflags = cargo.kwargs["env"]["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
                self.assertIn(f"link-arg=-Wl,-sectcreate,__TEXT,__entitlements,{entitlements}", rustflags)
                output = target_dir / "ios-spike-hosts"
                bundle = output / "fesTermSpike.app"
                copy.assert_called_once_with(target_dir / "aarch64-apple-ios-sim/debug/festerm-mobile",
                                             bundle / "festerm-mobile")
                self.assertTrue((bundle / "Info.plist").is_file())
                self.assertTrue((output / "build-receipt.json").is_file())
                archive.assert_called_once_with(str(output / "fesTermSpike-simulator"), "gztar",
                                                root_dir=output, base_dir=bundle.name)

    def test_host_client_graph_feature_is_forwarded_without_desktop_defaults(self):
        with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, "festerm-mobile v0.17.1")) as run:
            build.check_dependencies("aarch64-apple-ios", host_clients=True)
            self.assertEqual(run.call_args.args[run.call_args.args.index("--features") + 1], "host-clients")

    def test_live_feature_is_forwarded_to_cargo_graph_inspection(self):
        with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, "festerm-mobile v0.11.1")) as run:
            build.check_dependencies("aarch64-apple-ios", live_ssh=True)
        self.assertIn("--features", run.call_args.args)
        self.assertIn("live-ssh", run.call_args.args)

    def test_bridge_graph_is_inspected_with_only_the_portable_client_feature(self):
        with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, "festerm-tunnel-bridge v0.11.1")) as run:
            build.check_dependencies("aarch64-apple-ios", "festerm-tunnel-bridge", False, True)
        args = run.call_args.args
        self.assertEqual(args[args.index("--no-default-features") + 1:][:2], ("--features", "client"))
        output = "festerm-tunnel-bridge v0.11.1\nfesterm-sessiond v0.11.1\n"
        with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, output)):
            with self.assertRaisesRegex(RuntimeError, "dependency boundary violated"):
                build.check_dependencies("aarch64-apple-ios", "festerm-tunnel-bridge", False, True)

    def test_real_ssh_graph_uses_target_qualified_normal_and_build_dependencies(self):
        output = "festerm-ssh v0.11.1\nfesterm-secret-store v0.11.1\nring v0.17.14\n"
        with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, output)) as run:
            build.check_dependencies("aarch64-apple-ios", "festerm-ssh")
        args = run.call_args.args
        self.assertEqual(args[:6], ("cargo", "tree", "--locked", "-p", "festerm-ssh", "--target"))
        self.assertIn("aarch64-apple-ios", args)
        self.assertIn("normal,build", args)

    def test_ios_refuses_desktop_secret_services_and_session_backends(self):
        for package in ("festerm-mobile", "festerm-ssh", "festerm-mobile-tunnels"):
            for dependency in (
                "windows-native-keyring-store",
                "zbus-secret-service-keyring-store", "festerm-pty", "festerm-sessiond",
                "festerm-serial", "cargo-packager-updater", "festerm",
            ):
                with self.subTest(package=package, dependency=dependency):
                    output = f"{package} v0.11.1\n{dependency} v1.0.0\n"
                    with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, output)):
                        with self.assertRaisesRegex(RuntimeError, "dependency boundary violated"):
                            build.check_dependencies("aarch64-apple-ios", package)

    def test_ios_allows_only_the_protected_keychain_store_feature(self):
        for package in ("festerm-mobile", "festerm-ssh"):
            with self.subTest(package=package):
                allowed = f"{package} v0.11.1\napple-native-keyring-store v1.0.2 protected,security-framework\n"
                with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, allowed)):
                    build.check_dependencies("aarch64-apple-ios", package)
        for features in ("keychain", "keychain,protected", ""):
            with self.subTest(features=features):
                output = f"festerm-ssh v0.11.1\napple-native-keyring-store v1.0.2 {features}\n"
                with patch.object(build, "run", return_value=subprocess.CompletedProcess([], 0, output)):
                    with self.assertRaisesRegex(RuntimeError, "dependency boundary violated"):
                        build.check_dependencies("aarch64-apple-ios", "festerm-ssh")

    def test_dependency_cli_checks_both_real_roots_on_device_and_simulator(self):
        with patch.object(build.sys, "argv", ["build", "--check-dependencies"]), \
                patch.object(build, "check_dependencies") as check, \
                patch.object(build, "run") as run:
            self.assertEqual(build.main(), 0)
        self.assertEqual([call.args for call in check.call_args_list], [
            ("aarch64-apple-ios",), ("aarch64-apple-ios", "festerm-ssh"), ("aarch64-apple-ios", "festerm-mobile-profiles"), ("aarch64-apple-ios", "festerm-sftp"),
            ("aarch64-apple-ios", "festerm-ios-lock"), ("aarch64-apple-ios", "festerm-mobile-docs"), ("aarch64-apple-ios", "festerm-host-setup"),
            ("aarch64-apple-ios", "festerm-tunnel-client"), ("aarch64-apple-ios", "festerm-tunnel-bridge", False, True), ("aarch64-apple-ios", "festerm-mobile-tunnels"),
            ("aarch64-apple-ios-sim",), ("aarch64-apple-ios-sim", "festerm-ssh"), ("aarch64-apple-ios-sim", "festerm-mobile-profiles"), ("aarch64-apple-ios-sim", "festerm-sftp"),
            ("aarch64-apple-ios-sim", "festerm-ios-lock"), ("aarch64-apple-ios-sim", "festerm-mobile-docs"), ("aarch64-apple-ios-sim", "festerm-host-setup"),
            ("aarch64-apple-ios-sim", "festerm-tunnel-client"), ("aarch64-apple-ios-sim", "festerm-tunnel-bridge", False, True), ("aarch64-apple-ios-sim", "festerm-mobile-tunnels"),
        ])
        run.assert_not_called()

    def test_failed_cargo_tree_is_never_treated_as_an_empty_allowed_graph(self):
        failure = subprocess.CalledProcessError(1, ["cargo", "tree"])
        with patch.object(build, "run", side_effect=failure):
            with self.assertRaises(subprocess.CalledProcessError):
                build.check_dependencies("aarch64-apple-ios", "festerm-ssh")


if __name__ == "__main__":
    unittest.main()
