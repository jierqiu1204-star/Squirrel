#!/usr/bin/env python3
"""Build Squirrel's exact-match index from official GitSkills Parquet tables."""

import argparse
from collections import defaultdict
from contextlib import closing
from dataclasses import dataclass, field
import gzip
from io import BytesIO
from itertools import groupby
import json
import math
from pathlib import Path
import re
import shutil
import sqlite3
import sys
from tempfile import TemporaryDirectory
from typing import Iterable
from uuid import uuid4


SCHEMA = 1
COLLECTED_AT = "2026-07"
SOURCE_LICENSE = "CC-BY-4.0"
ARTIFACT_COLUMNS = ("file_sha", "repo_full_name", "path", "filename")
REPOSITORY_COLUMNS = ("full_name", "stars")
FULL_ARTIFACT_ROWS = 3_797_117
FULL_REPOSITORY_ROWS = 282_200
MAX_CANDIDATES = 16
MAX_SHARD_BYTES = 32_768
MAX_DECODED_SHARD_BYTES = 256 * 1024
MAX_MANIFEST_BYTES = 32 * 1024
SHA = re.compile(r"[0-9a-fA-F]{40}")
REPOSITORY = re.compile(r"[A-Za-z0-9-]+/[A-Za-z0-9._-]+")
SNAPSHOT = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9_-]{0,95}")
UNSAFE_PATH_CHAR = re.compile(r"[\x00-\x1f\x7f-\x9f\\:]")
ATTRIBUTION = """# GitSkills data attribution

This index contains file digests, repository names, paths, and star counts from
**GitSkills: A Dataset of Agent Skills on GitHub**, by Giuseppe Destefanis,
Daniel Graziotin, Matteo Vaccargiu, and Marco Ortu.

- Dataset: <https://doi.org/10.5281/zenodo.21875637>
- Parquet mirror: <https://huggingface.co/datasets/mvaccargiu/gitskills>
- Paper: <https://arxiv.org/abs/2608.10906>
- Dataset license: <https://creativecommons.org/licenses/by/4.0/>

Squirrel filters the source to exact `SKILL.md` names, groups occurrences by
Git blob SHA-1, and retains total counts and ranked candidates. It omits skill
contents, Git author information, and commit messages. Index matches identify
occurrences in the July 2026 snapshot.
"""


@dataclass
class Statistics:
    artifact_rows: int = 0
    repository_rows: int = 0
    rejected_artifact_rows: int = 0
    indexed_occurrences: int = 0
    indexed_hashes: int = 0
    truncated_hashes: int = 0
    split: list[str] = field(default_factory=list)
    shard_sizes: list[int] = field(default_factory=list)

    def report(self):
        sizes = sorted(self.shard_sizes)

        def percentile(fraction):
            return sizes[math.ceil(fraction * len(sizes)) - 1] if sizes else 0

        return {
            "artifact_rows": self.artifact_rows,
            "repository_rows": self.repository_rows,
            "rejected_artifact_rows": self.rejected_artifact_rows,
            "indexed_occurrences": self.indexed_occurrences,
            "indexed_hashes": self.indexed_hashes,
            "truncated_hashes": self.truncated_hashes,
            "split_prefixes": len(self.split),
            "shard_count": len(sizes),
            "disk_files": len(sizes) + 2,
            "compressed_bytes": sum(sizes),
            "p50_compressed_bytes": percentile(0.50),
            "p95_compressed_bytes": percentile(0.95),
            "max_compressed_bytes": sizes[-1] if sizes else 0,
        }


def source_path(path):
    if not isinstance(path, str) or path.rsplit("/", 1)[-1] != "SKILL.md":
        return False
    if len(path.encode("utf-8")) > 1024 or UNSAFE_PATH_CHAR.search(path):
        return False
    return all(part.lower() not in {"", ".", "..", ".git"} for part in path.split("/"))


def repository_name(name):
    if not isinstance(name, str) or not REPOSITORY.fullmatch(name):
        return None
    if name.rsplit("/", 1)[-1] in {".", ".."}:
        return None
    return name.lower()


def artifact(sha, repo, path, filename):
    if filename != "SKILL.md" or not isinstance(sha, str) or not SHA.fullmatch(sha):
        return None
    name = repository_name(repo)
    if name is None or not source_path(path):
        return None
    return bytes.fromhex(sha), name, path


def repository(name, stars):
    name = repository_name(name)
    if name is None:
        return None
    if type(stars) is not int or not 0 <= stars <= 9_223_372_036_854_775_807:
        stars = None
    return name, stars


def parquet_batches(paths, columns):
    try:
        from pyarrow.parquet import ParquetFile
    except ImportError as error:
        raise RuntimeError("Install pyarrow in the build environment to read Parquet") from error

    for path in paths:
        print(f"Reading {path.name}", file=sys.stderr, flush=True)
        source = ParquetFile(path)
        for batch in source.iter_batches(columns=list(columns), batch_size=24_000):
            arrays = (batch.column(batch.schema.get_field_index(name)).to_pylist() for name in columns)
            yield zip(*arrays, strict=True)


def load_database(database, artifact_batches, repository_batches, stats):
    database.executescript(
        """
        PRAGMA journal_mode = OFF;
        PRAGMA synchronous = OFF;
        CREATE TABLE artifacts(sha BLOB, repo TEXT, path TEXT, PRIMARY KEY (sha, repo, path)) WITHOUT ROWID;
        CREATE TABLE repositories(repo TEXT PRIMARY KEY, stars INTEGER) WITHOUT ROWID;
        """
    )
    for batch in repository_batches:
        values = []
        for row in batch:
            stats.repository_rows += 1
            if parsed := repository(*row):
                values.append(parsed)
        database.executemany(
            """
            INSERT INTO repositories(repo, stars) VALUES (?, ?)
            ON CONFLICT(repo) DO UPDATE SET stars=excluded.stars
            WHERE excluded.stars IS NOT NULL AND (stars IS NULL OR excluded.stars > stars)
            """,
            values,
        )
    for batch in artifact_batches:
        values = []
        for row in batch:
            stats.artifact_rows += 1
            if parsed := artifact(*row):
                values.append(parsed)
            else:
                stats.rejected_artifact_rows += 1
        database.executemany("INSERT OR IGNORE INTO artifacts VALUES (?, ?, ?)", values)
    database.commit()


def postings(database, stats):
    rows = database.execute(
        """
        SELECT a.sha, a.repo, a.path, r.stars
        FROM artifacts a LEFT JOIN repositories r ON a.repo = r.repo
        ORDER BY a.sha, r.stars IS NULL, r.stars DESC, a.repo, a.path
        """
    )
    for sha, occurrences in groupby(rows, key=lambda row: row[0]):
        count = 0
        candidates = []
        for _, repo, path, stars in occurrences:
            count += 1
            if len(candidates) < MAX_CANDIDATES:
                candidates.append([repo, path, stars])
        stats.indexed_hashes += 1
        stats.indexed_occurrences += count
        stats.truncated_hashes += count > MAX_CANDIDATES
        yield sha.hex(), [count, candidates]


def gzip_json(value):
    data = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    stream = BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=stream, compresslevel=6, mtime=0) as zipped:
        zipped.write(data)
    return stream.getvalue()


def encoded_shard(snapshot, prefix, hits):
    return gzip_json({"schema": SCHEMA, "snapshot": snapshot, "prefix": prefix, "hits": hits})


def check_shard(prefix, data, max_bytes):
    if len(data) > max_bytes:
        return f"Shard {prefix} is {len(data)} compressed bytes, over the {max_bytes}-byte limit"
    decoded_bytes = len(gzip.decompress(data))
    if decoded_bytes > MAX_DECODED_SHARD_BYTES:
        return f"Shard {prefix} is {decoded_bytes} decoded bytes, over the {MAX_DECODED_SHARD_BYTES}-byte limit"
    return None


def write_shard(destination, prefix, data, stats):
    folder = destination / prefix[:2]
    folder.mkdir(exist_ok=True)
    (folder / f"{prefix}.json.gz").write_bytes(data)
    stats.shard_sizes.append(len(data))


def write_prefix(destination, snapshot, prefix, hashes, stats, max_bytes):
    data = encoded_shard(snapshot, prefix, hashes)
    if check_shard(prefix, data, max_bytes) is None:
        write_shard(destination, prefix, data, stats)
        return
    stats.split.append(prefix)
    child = defaultdict(dict)
    for sha, value in hashes.items():
        child[sha[:6]][sha] = value
    for subprefix, hits in child.items():
        data = encoded_shard(snapshot, subprefix, hits)
        if error := check_shard(subprefix, data, max_bytes):
            raise RuntimeError(error)
        write_shard(destination, subprefix, data, stats)


def build_index(output, snapshot, source_revision, artifact_batches, repository_batches,
                require_full=False, max_bytes=MAX_SHARD_BYTES):
    if not SNAPSHOT.fullmatch(snapshot):
        raise ValueError("Snapshot names must contain only ASCII letters, digits, underscore or hyphen")
    if not SHA.fullmatch(source_revision):
        raise ValueError("Source revision must be a pinned 40-digit Git commit")
    if output.exists():
        raise ValueError(f"Output directory already exists: {output}")
    output.parent.mkdir(parents=True, exist_ok=True)
    stats = Statistics()

    # The public files inherit the destination parent's permissions on Windows.
    staging = output.parent / f".gitskills-publish-{uuid4().hex}"
    staging.mkdir()
    try:
        with (
            TemporaryDirectory(prefix=".gitskills-build-", dir=output.parent) as scratch,
            closing(sqlite3.connect(Path(scratch) / "index.db")) as database,
        ):
            load_database(database, artifact_batches, repository_batches, stats)
            if require_full and (stats.artifact_rows, stats.repository_rows) != (FULL_ARTIFACT_ROWS, FULL_REPOSITORY_ROWS):
                raise ValueError(f"Expected the full July corpus, got {stats.artifact_rows} artifact rows and {stats.repository_rows} repository rows")
            print(f"Building shards from {stats.artifact_rows:,} artifact rows", file=sys.stderr, flush=True)
            target = staging / f"v{SCHEMA}" / snapshot
            target.mkdir(parents=True)
            for index, (prefix, values) in enumerate(groupby(postings(database, stats), key=lambda item: item[0][:4]), start=1):
                write_prefix(target, snapshot, prefix, dict(values), stats, max_bytes)
                if index % 4096 == 0:
                    print(f"Built {index:,} prefixes and {stats.indexed_hashes:,} hashes", file=sys.stderr, flush=True)
            (target / "ATTRIBUTION.md").write_text(ATTRIBUTION, encoding="utf-8", newline="\n")
            manifest = {
                "schema": SCHEMA,
                "snapshot": snapshot,
                "source_revision": source_revision.lower(),
                "collected_at": COLLECTED_AT,
                "license": SOURCE_LICENSE,
                "split": stats.split,
                **stats.report(),
            }
            manifest_bytes = (json.dumps(manifest, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8")
            if len(manifest_bytes) > MAX_MANIFEST_BYTES:
                raise RuntimeError(f"latest.json is {len(manifest_bytes)} bytes, over the {MAX_MANIFEST_BYTES}-byte limit")
            (staging / "latest.json").write_bytes(manifest_bytes)
        staging.rename(output)
    finally:
        if staging.exists():
            shutil.rmtree(staging)
    return manifest


def parquet_paths(roots: Iterable[Path]):
    result = []
    for root in roots:
        if root.is_file() and root.suffix == ".parquet":
            result.append(root)
        elif root.is_dir():
            result.extend(root.glob("*.parquet"))
        else:
            raise ValueError(f"Not a Parquet input: {root}")
    if not result:
        raise ValueError("No Parquet inputs found")
    return sorted(set(result))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--artifacts", type=Path, nargs="+", required=True)
    parser.add_argument("--repos", type=Path, nargs="+", required=True)
    parser.add_argument("--source-revision", required=True, help="Pinned Hugging Face Git commit")
    parser.add_argument("--snapshot", help="Public immutable snapshot name")
    parser.add_argument("--output", type=Path, required=True, help="New publication directory")
    parser.add_argument("--require-full", action="store_true", help="Reject partial July input")
    args = parser.parse_args()
    snapshot = args.snapshot or f"gitskills-{COLLECTED_AT}-{args.source_revision.lower()[:12]}"
    try:
        manifest = build_index(
            args.output, snapshot, args.source_revision,
            parquet_batches(parquet_paths(args.artifacts), ARTIFACT_COLUMNS),
            parquet_batches(parquet_paths(args.repos), REPOSITORY_COLUMNS),
            args.require_full,
        )
    except (OSError, RuntimeError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"GitSkills build failed: {error}\n")
    print(json.dumps(manifest, indent=2), flush=True)


if __name__ == "__main__":
    main()
