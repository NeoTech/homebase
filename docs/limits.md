# Limits for small and big machines

homebase works out first values from your machine. They are a start, not a measurement. Look at
`buildq top` while your agents work, and change them.

| Setting | First value | Where |
|---|---|---|
| threads for all builds | one for each processor, but at most one for each 2 GB of memory | `buildq set threads N` |
| builds at once | a quarter of the threads, from 2 to 8, but at most one for each 50 GB of free disk | `buildq set max_runs N` |
| brake for a hot drive (Linux) | on at 75 °C, off below 68 °C | `buildq set disk_temp_high N`, `buildq set disk_temp_low N` |
| size of the sccache cache | a tenth of the free disk, from 5 to 100 GB | `~/.config/sccache/config` |

Three examples:

| Machine | Threads | Builds at once | Cache |
|---|---|---|---|
| 4 processors, 8 GB, 80 GB free | 4 | 1 | 8 GB |
| 16 processors, 16 GB, 400 GB free | 8 | 2 | 40 GB |
| 32 processors, 128 GB, 1500 GB free | 32 | 8 | 100 GB |

The guide shows its two numbers for builds and asks for yours. As a command:

    homebase install buildq --threads 8 --builds 2

homebase writes these files once. After a change of the machine, change them yourself. `buildq set`
without more shows all values and where they come from.

## The disk is often the real limit

Many builds that link at the same time can stop a machine while its processors have almost
nothing to do. More threads make that worse.

- **How to see it:** `buildq top` shows a high disk pressure, the load is high, and the processors
  are idle.
- **What to do:** first fewer builds at once, then fewer threads.
- **Room:** each clone has its own build folder, and that of a larger Rust project can have tens
  of GB. Plan for all agents together. `min_disk` in the settings of roost warns you in time;
  homebase sets it to 50 GB.
- **Build folders:** one for each agent, and use it again. Delete those of work that is done.
- **SSD:** many deleted files make it slow if nobody tells it. `sudo systemctl enable --now
  fstrim.timer` does that once a week. If your agents delete a lot, once a day is better:
  `sudo systemctl edit fstrim.timer`, with

      [Timer]
      OnCalendar=
      OnCalendar=daily

## A drive that gets too hot

An SSD that is too hot slows itself down, and then all builds stand still. On Linux, buildq reads the
temperature of the drives. At `disk_temp_high`, builds get no new threads, and no second build starts.
Below `disk_temp_low`, all goes on as before. `buildq --status` says for example
`disk 78 C, brake ON`.

- A drive that is always hot, or one that works well above 75 °C: set both values higher.
- No brake at all: `buildq set disk_temp_high off`.
- buildq uses the same two values also if your settings file does not name them.

More about it is in the
[README of buildq](https://github.com/NeoTech/buildq#when-a-drive-is-too-hot).

## Memory

- About 2 GB for each compiler thread is a careful value. A large link step can need more.
- Each agent session needs memory too, also when it waits.
- Never put `TMPDIR` on a disk in memory (`tmpfs`, often `/tmp`). A few large files fill it, and
  then no program can write there. The workers from homebase have a `TMPDIR` on the disk.

## sccache

- It counts the processors when it starts, not the threads of buildq. If you set `threads` much
  lower than your processors, read
  [With sccache](https://github.com/NeoTech/buildq#with-sccache) in the README of buildq.
- It cannot keep what cargo compiles "incrementally". For debug builds that is your own code; the
  dependencies are kept. `CARGO_INCREMENTAL=0` changes that. Try which one is faster for you.
