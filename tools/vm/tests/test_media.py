import hashlib
import io
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from common import LabError
from provision import install, media


class Media(unittest.TestCase):
    def test_redirect(self):
        p = media.Redirect(media.MS)
        for url in (
            "https://download.microsoft.com.example",
            "https://x@download.microsoft.com",
            "http://download.microsoft.com",
            "https://download.microsoft.com:444",
        ):
            with self.assertRaisesRegex(LabError, "source"):
                p.redirect_request(None, None, 302, None, None, url)

    def test_download(self):
        url = "https://download.microsoft.com/test"
        sha = hashlib.sha256(b"verified").hexdigest()
        with TemporaryDirectory() as d, patch("provision.media.build_opener") as opener:
            dest = Path(d) / "file"
            for src in [
                io.BytesIO(b"wrong"),
                io.BytesIO(b"broken"),
                io.BytesIO(b"verified"),
            ]:
                src.geturl = lambda: url
                opener.return_value.open.return_value = src
                if src.getvalue() == b"broken":
                    src.read = lambda n: (_ for _ in ()).throw(ConnectionError())
                if src.getvalue() == b"verified":
                    media.fetch(dest, url, sha)
                    self.assertEqual(dest.read_bytes(), b"verified")
                else:
                    with self.assertRaisesRegex(LabError, "source"):
                        media.fetch(dest, url, sha)
                    self.assertFalse(list(dest.parent.iterdir()))
            dest.write_bytes(b"invalid")
            with self.assertRaisesRegex(LabError, "source"):
                media.fetch(dest, url, sha)

    def test_consent(self):
        for flag in (None, False, "yes"):
            with self.assertRaisesRegex(LabError, "terms"):
                install.answer(flag)
        self.assertIn(b"<AcceptEula>true", install.answer(True))
        self.assertNotIn(b"Password", install.answer(True))

    def test_shape_matters_before_typing(self):
        from unittest.mock import MagicMock

        from provision import guest

        slot = MagicMock()
        fake = MagicMock()
        fake.resolve.return_value = fake
        fake.stat.return_value.st_uid = 0
        fake.stat.return_value.st_mode = 0o600
        fake.read_text.return_value = "x" * 20
        with (
            patch.object(guest, "Path", return_value=fake),
            patch.object(guest, "frame", return_value=b"\0" * (1280 * 800 * 3)),
            patch.object(guest.time, "monotonic", side_effect=[1, 3]),
            patch.object(guest.time, "sleep"),
            patch.object(guest, "type_text") as send,
        ):
            with self.assertRaisesRegex(LabError, "focus"):
                guest.login(slot, dict(secret_file="dummy", login_shape="f" * 64), 2)
            send.assert_not_called()

    def test_reject_layered_base(self):
        from provision import guest

        with (
            patch.object(guest, "verify"),
            patch.object(
                guest,
                "call",
                return_value=b'{"format":"qcow2","backing-filename":"other"}',
            ),
        ):
            with self.assertRaisesRegex(LabError, "base"):
                guest.image("disk", "0" * 64)
