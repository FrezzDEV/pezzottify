# Backups

What in Pezzottify's data must be backed up, what can be rebuilt, and how the
production backup is taken. The list itself is code:
`pezzottify-server/src/backup/classification.rs`.

## What is backed up

| Where | Entry | Class | Contents |
|---|---|---|---|
| `db_dir` | `user.db` | backup | accounts, roles, devices, playlists, likes, settings, listening history, impressions, notifications, push registrations |
| `db_dir` | `server.db` | backup | bug reports and attachments, report integrations, catalog events, job schedules and history, what's new batches |
| `db_dir` | `catalog.db` | backup | imported catalog metadata (its import source is not kept) plus local state: downloaded audio, availability, MusicBrainz ids, lyrics, embeddings, related artists, genres |
| `db_dir` | `enrichment.db` | backup | metadata from MusicBrainz, Last.fm and others; rebuilding takes weeks of rate-limited requests |
| `db_dir` | `ingestion.db`, `ingestion_uploads/` | backup | ingestion jobs, files, review queue and the uploaded files |
| `db_dir` | `download_queue.db` | backup | users' download requests, their state and audit log |
| `db_dir` | `cron_downloader.db` | backup | the album worker's download history |
| `db_dir` | `vapid_private_key.pem` | backup | Web Push signing key; a new one invalidates every subscription |
| `db_dir` | `search.db` | **derivable** | full-text index rebuilt from `catalog.db`; popularity recomputed from `user.db` |
| `media_path` | `audio/` | backup | downloaded and ingested audio, the only copy |
| `media_path` | `images/` | backup | catalog images, some of unknown origin |

A backup takes everything except the derivable entries. Anything else found in
`db_dir` is therefore backed up by default, never silently dropped.

`search.db` holds only rebuildable data. Impressions (validated page views that
feed popularity) used to live there; they are user data, so they moved to
`user.db` (schema 17). On the first start of a server with this change, the
rows still in `search.db` are copied to `user.db` and the old tables dropped.

### Keeping the list true

Two tests in `classification.rs` fail when the list goes stale:

- every database path in the configuration, the push key, the ingestion upload
  directory and the album worker's history must have an entry;
- every table the search vault creates must be named in `SEARCH_DB_TABLES`, the
  tables declared derivable. A new table that holds data nothing else can
  rebuild belongs in another database, not in `search.db`.

When you add a database: add its entry, then add it to the production archive's
`sqlite` list (below). The archive refuses to run while `db_dir` has a database
that is neither archived nor derivable.

## Production backup (penso1 → ScT)

Pezzottify runs on penso1; homelab's `sct-archive` uploads it to ScT on farlab,
in three archives (configuration and restore steps in homelab's
`sct-archive/README.md`). Each is a directory tree in ScT, updated in place:
files whose size and mtime are unchanged are not read again, and nothing is
written on penso1. Databases are read live, inside one read transaction, while
the server runs.

| Archive | When | Contents |
|---|---|---|
| `pezzottify` | nightly | every backed-up database except `catalog.db`, as SQL dumps (`<name>.db.sql`); `ingestion_uploads/`; the push key |
| `pezzottify-catalog` | weekly | `catalog.db` as a SQL dump (`catalog.db.sql`) |
| `pezzottify-media` | weekly, after the catalog | `audio/` and `images/` |

ScT stores each ~1 MB content-defined chunk once, so a run uploads only what
changed: a few megabytes on a normal night, and the new audio once a week.
Databases are sent as SQL dumps because a dump keeps rows in key order without
indexes, so a few changed rows change a few chunks; a raw file copy scatters
them over the whole file. The dump is generated in memory from the read
transaction (twice per upload: to plan, then to send) and never stored.

## Restoring

1. Stop the server.
2. Download each archive's latest snapshot into place and give the files to the
   server's user (ScT keeps no owners). Load every `<name>.db.sql` with
   `sqlite3 <name>.db < <name>.db.sql`, then delete the dumps.
3. Start the server without a `search.db`. It builds the index from
   `catalog.db` in the background (hours for the full catalog; search answers
   only from what is indexed meanwhile), and the popularity job recomputes
   popularity on its next run.

Audio newer than the latest media archive is lost, and the catalog may point
at files that are gone. The manual `missing_files_watchdog` job lists them in
its default dry run, and with `mode: actual` queues their download again.
