"""python -m unittest tools/test_compare_requests.py"""
import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import compare_requests as c


def take(*ops):
    rows = []
    for text in ops:
        op, _, data = text.partition(":")
        rows.append({"ms": 0, "dir": "in", "op": op, "len": len(data) // 2, "hex": data})
    return rows


class Compare(unittest.TestCase):
    def test_reports_each_kind_of_difference(self):
        lines = c.compare([take("7005:01", "3080:01", "7034:0011", "7021:01")], [take("3080:01", "7005:0102", "3080:01", "7074:01", "7021:01", "7021:01")], {})
        self.assertEqual(lines, [
            "missing   7034 unknown",
            "extra     7074 unknown",
            "contents  7005 unknown: 01.. 2 bytes, reference 01.. 1 bytes",
            "count     3080 unknown: 2, reference 1",
            "order     7005 unknown comes before 3080 unknown in the reference",
        ])

    def test_what_varies_in_the_reference_is_no_difference(self):
        reference = [take("7001:01", "3080:01"), take("3080:01", "7001:01", "7001:01")]
        self.assertEqual(c.compare(reference, [take("7001:01", "3080:01")], {}), [])

    def test_names_and_object_ids_are_no_difference(self):
        a = [take("7001:0141", "7045:05000000")]
        self.assertEqual(c.compare(a, [take("7001:024142", "7045:06000000")], {}), [])
        self.assertEqual(len(c.compare(a, [take("7001:0141", "7045:05")], {})), 1)
        self.assertEqual(c.compare([take("7060:b017000004", "7081:b0170000")], [take("7060:be17000004", "7081:be170000")], {}), [])

    def test_folders_replies_and_cut_lines(self):
        with tempfile.TemporaryDirectory() as folder:
            for client, op in (("a", "7001"), ("b", "7001")):
                scene = Path(folder, client, "login")
                scene.mkdir(parents=True)
                rows = take(op + ":01") + [{"ms": 1, "dir": "out", "op": "B001" if client == "a" else "B002", "len": 0}]
                scene.joinpath("1-agent-1.jsonl").write_text("\n".join(map(json.dumps, rows)) + '\n{"ms":')
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(c.main(Path(folder, "a"), Path(folder, "b")), 0)
            self.assertIn("same requests", out.getvalue())
            self.assertIn("1 of ", out.getvalue())

    def test_scenes_leave_out_the_sign_in(self):
        rows = [(0, {"ms": ms, "dir": "in", "op": op}) for ms, op in ((90_000, "610A"),)]
        rows += [(1, {"ms": ms, "dir": "in", "op": op}) for ms, op in ((5, "7001"), (900, "34C6"), (10_006, "7021"))]
        self.assertEqual([r["op"] for _, r in c.without_sign_in(rows)], ["7021"])


if __name__ == "__main__":
    unittest.main()
