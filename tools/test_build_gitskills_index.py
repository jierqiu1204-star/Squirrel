import gzip
import importlib.util
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("gitskills_builder", Path(__file__).with_name("build-gitskills-index.py"))
BUILDER = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = BUILDER
SPEC.loader.exec_module(BUILDER)
REVISION = "0" * 40


def read_shard(path):
    return json.loads(gzip.decompress(path.read_bytes()))


class IndexBuilderTests(unittest.TestCase):
    def test_candidates_are_ranked_deduplicated_and_capped(self):
        sha = "a" * 40
        artifacts = [(sha, f"Org/repo-{i:02}", "nested/SKILL.md", "SKILL.md") for i in range(20)]
        artifacts.extend([
            (sha, "org/REPO-19", "nested/SKILL.md", "SKILL.md"),
            (sha, "org/invalid-filename", "nested/skill.md", "skill.md"),
            (sha, "org/invalid-traversal", "../SKILL.md", "SKILL.md"),
            ("wrong", "org/invalid-sha", "SKILL.md", "SKILL.md"),
        ])
        repos = [(f"org/repo-{i:02}", i) for i in range(1, 19)]
        repos.extend([("org/repo-19", 19), ("Org/repo-19", None), ("org/repo-00", 0)])
        with TemporaryDirectory() as root:
            output = Path(root) / "publish"
            manifest = BUILDER.build_index(output, "current", REVISION, [artifacts], [repos])
            shard = read_shard(output / "v1/current/aa/aaaa.json.gz")
            total, candidates = shard["hits"][sha]
            self.assertEqual(total, 20)
            self.assertEqual(len(candidates), 16)
            self.assertEqual(candidates[0], ["org/repo-19", "nested/SKILL.md", 19])
            self.assertEqual(candidates[-1], ["org/repo-04", "nested/SKILL.md", 4])
            self.assertEqual(manifest["indexed_hashes"], 1)
            self.assertEqual(manifest["indexed_occurrences"], 20)
            self.assertEqual(manifest["rejected_artifact_rows"], 3)
            self.assertEqual(manifest["truncated_hashes"], 1)
            self.assertEqual(manifest["disk_files"], 3)

    def test_public_shards_are_reproducible_and_oversized_prefixes_split(self):
        sha1, sha2 = (f"abcd{i:02x}" + str(i) * 34 for i in (1, 2))
        artifacts = [(sha1, "Org/unknown", "somewhere/SKILL.md", "SKILL.md"),
                     (sha2, "Org/known", "different/SKILL.md", "SKILL.md")]
        repos = [("org/known", 0)]
        hits = {sha1: [1, [["org/unknown", "somewhere/SKILL.md", None]]],
                sha2: [1, [["org/known", "different/SKILL.md", 0]]]}
        cap = max(len(BUILDER.encoded_shard("current", sha[:6], {sha: hit})) for sha, hit in hits.items())
        self.assertGreater(len(BUILDER.encoded_shard("current", "abcd", hits)), cap)
        with TemporaryDirectory() as root:
            outputs = [Path(root) / leaf for leaf in ("first", "second")]
            first = BUILDER.build_index(outputs[0], "current", REVISION, [artifacts], [repos], max_bytes=cap)
            second = BUILDER.build_index(outputs[1], "current", REVISION, [artifacts[::-1]], [repos[::-1]], max_bytes=cap)
            self.assertEqual(first, second)
            self.assertEqual(first["split"], ["abcd"])
            self.assertEqual(first["shard_count"], 2)
            for sha in hits:
                path = Path("v1/current/ab") / f"{sha[:6]}.json.gz"
                self.assertEqual((outputs[0] / path).read_bytes(), (outputs[1] / path).read_bytes())
                self.assertEqual(read_shard(outputs[0] / path)["hits"][sha], hits[sha])
            self.assertFalse((outputs[0] / "v1/current/ab/abcd.json.gz").exists())

    def test_partial_input_cannot_publish_as_the_full_corpus(self):
        with TemporaryDirectory() as root:
            output = Path(root) / "publish"
            with self.assertRaisesRegex(ValueError, "Expected the full July corpus"):
                BUILDER.build_index(output, "current", REVISION, [[]], [[]], require_full=True)
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_publication_stages_beside_output_to_inherit_permissions(self):
        row = ("a" * 40, "org/example", "folder/SKILL.md", "SKILL.md")
        write_prefix = BUILDER.write_prefix
        with TemporaryDirectory() as root:
            output = Path(root) / "publish"

            def check_staging(destination, *args):
                staging = destination.parent.parent
                self.assertEqual(staging.parent, output.parent)
                self.assertNotEqual(staging, output)
                self.assertFalse(output.exists())
                return write_prefix(destination, *args)

            with patch.object(BUILDER, "write_prefix", side_effect=check_staging) as write:
                BUILDER.build_index(output, "current", REVISION, [[row]], [[]])
                write.assert_called_once()
            self.assertEqual(list(Path(root).iterdir()), [output])

    def test_decoded_shard_and_manifest_limits_fail_closed(self):
        sha = "a" * 40
        row = (sha, "org/example", "folder/SKILL.md", "SKILL.md")
        with TemporaryDirectory() as root:
            output = Path(root) / "publish"
            with patch.object(BUILDER, "MAX_DECODED_SHARD_BYTES", 8):
                with self.assertRaisesRegex(RuntimeError, "decoded bytes"):
                    BUILDER.build_index(output, "current", REVISION, [[row]], [[]])
            self.assertFalse(output.exists())
            with patch.object(BUILDER, "MAX_MANIFEST_BYTES", 8):
                with self.assertRaisesRegex(RuntimeError, "latest.json"):
                    BUILDER.build_index(output, "current", REVISION, [[row]], [[]])
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
