"""Run the release workflow's own shell steps without contacting GitHub."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import yaml

REPO = Path(__file__).resolve().parents[1]
JOBS = yaml.safe_load((REPO / ".github/workflows/release.yml").read_text())["jobs"]
VERSION = subprocess.check_output(["sh", REPO / "tools/version.sh"], text=True).strip()
FILES = [f"aconsole-{VERSION}-{suffix}" for suffix in (
    "linux-amd64.deb", "linux-x86_64.rpm", "linux-x86_64.tar.gz",
    "windows-x86_64-setup.exe", "windows-x86_64.zip")]


def script(job, name):
    return next(step["run"] for step in JOBS[job]["steps"] if step.get("name") == name)


class Release(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dist = Path(tmp.name) / "down loads"
        self.dist.mkdir()
        for name in FILES:
            (self.dist / name).write_text(f"sample {name}")
        self.checksums()

    def checksums(self):
        (self.dist / "SHA256SUMS").write_text("".join(
            f"{hashlib.sha256((self.dist / name).read_bytes()).hexdigest()}  {name}\n" for name in FILES))

    def run_step(self, command, cwd=REPO, **env):
        # The runner uses the same options for a step without an explicit shell.
        return subprocess.run(["bash", "-e", "-c", command], cwd=cwd, env=dict(os.environ, **env),
                              capture_output=True, text=True)

    def test_only_matching_tags_pass(self):
        step = script("version", "Match a release tag with the package version")
        for ref, passes in {
            f"refs/tags/v{VERSION}": True, "refs/heads/main": True, "refs/pull/1/merge": True,
            "refs/heads/v0.0.0": True, "refs/tags/v0.0.0": False, f"refs/tags/v{VERSION}-rc.1": False,
        }.items():
            with self.subTest(ref=ref):
                name = ref.split("/", 2)[2]
                result = self.run_step(step, GITHUB_REF=ref, GITHUB_REF_NAME=name)
                self.assertEqual(result.returncode == 0, passes, result.stderr)

    def test_publishing_needs_every_job_and_a_pushed_tag(self):
        publish = JOBS["publish"]
        self.assertEqual(set(publish["needs"]), set(JOBS) - {"publish"})
        self.assertEqual(publish["if"], "github.event_name == 'push' && !github.event.deleted"
                                        " && startsWith(github.ref, 'refs/tags/v')")
        self.assertEqual(publish["permissions"], {"contents": "write"})
        for name, job in JOBS.items():
            if name != "publish":
                self.assertNotIn("permissions", job)
        self.assertFalse([step for step in publish["steps"] if "checkout" in step.get("uses", "")])

    def test_incomplete_or_altered_downloads_are_rejected(self):
        def check():
            return subprocess.run(["sh", REPO / "tools/check-release.sh", self.dist],
                                  capture_output=True, text=True).returncode

        verify = script("publish", "Verify the downloads")
        self.assertEqual(check(), 0)
        self.assertEqual(self.run_step(verify, self.dist).returncode, 0)
        for name in FILES:
            path = self.dist / name
            original = path.read_bytes()
            with self.subTest(name=name):
                path.write_bytes(original + b"!")
                self.assertNotEqual(check(), 0)
                self.assertNotEqual(self.run_step(verify, self.dist).returncode, 0)
                path.unlink()
                self.assertNotEqual(check(), 0)
                self.assertNotEqual(self.run_step(verify, self.dist).returncode, 0)
                path.write_bytes(b"")
                self.checksums()
                self.assertNotEqual(check(), 0)
                path.write_bytes(original)
                self.checksums()
        for extra in (".hidden", "aconsole-0.0.1-linux-amd64.deb"):
            with self.subTest(extra=extra):
                (self.dist / extra).touch()
                self.assertNotEqual(check(), 0)
                (self.dist / extra).unlink()
        sums = self.dist / "SHA256SUMS"
        sums.write_text("".join(sums.read_text().splitlines(keepends=True)[1:]))
        self.assertNotEqual(check(), 0)

    def test_release_command(self):
        # The stub records its arguments. EXISTS makes the lookup find a release.
        stub = self.dist.parent / "gh"
        stub.write_text('#!/bin/sh\nif [ "$2" = view ]; then test -n "$EXISTS"; exit; fi\n'
                        'printf "%s\\n" "$@" >"$CALLS"\n')
        stub.chmod(0o755)
        calls = self.dist.parent / "calls"
        tag = f"v{VERSION}"
        env = dict(PATH=f"{stub.parent}:{os.environ['PATH']}", CALLS=str(calls), EXISTS="",
                   GITHUB_REF_NAME=tag, GITHUB_REPOSITORY="owner/aconsole",
                   GITHUB_SERVER_URL="https://github.example")
        step = script("publish", "Create a release for the existing tag")
        result = self.run_step(step, self.dist, **env)
        self.assertEqual(result.returncode, 0, result.stderr)
        arguments = calls.read_text().splitlines()
        self.assertEqual(arguments[:3], ["release", "create", tag])
        self.assertIn("--verify-tag", arguments)
        self.assertEqual(sorted(arguments[-len(FILES) - 1:]), sorted([*FILES, "SHA256SUMS"]))
        self.assertIn(f"https://github.example/owner/aconsole/blob/{tag}/docs/installation.md",
                      arguments[arguments.index("--notes") + 1])
        calls.unlink()
        self.assertNotEqual(self.run_step(step, self.dist, **dict(env, EXISTS="1")).returncode, 0)
        self.assertFalse(calls.exists())


if __name__ == "__main__":
    unittest.main()
