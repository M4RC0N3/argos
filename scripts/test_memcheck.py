"""The measurement's reading and verdict, on made-up outputs (python3 -m unittest, in a container)."""
import json, os, sys, tempfile, unittest

sys.path.insert(0, os.path.dirname(__file__))
import memcheck  # noqa: E402

VMMAP = """Process:         com.apple.WebKit.WebContent [4242]
Physical footprint:         700.0M
Physical footprint (peak):  1.2G

REGION TYPE                        SIZE     SIZE     SIZE     SIZE     SIZE     SIZE     SIZE    COUNT (non-coalesced)
===========                     ======= ========    =====  ======= ========   ======    =====  =======
CG Raster Data                    3072K       0K       0K    3072K       0K       0K       0K        3
Untagged (graphics)               3360K    3344K    1024K    2048K       0K    3344K       0K        6
WebAssembly Memory                64.0M    10.0M    10.0M     6.0M       0K       0K       0K        2
WebKit Malloc                      1.4G    37.1M    36.6M   397.9M       0K       0K       0K       46
__CTF                               824      824       0K       0K       0K       0K       0K        1
owned unmapped (graphics)        523.1M    95.6M    95.0M    54.0M       0K       0K       0K     1752
===========                     ======= ========    =====  ======= ========   ======    =====  =======
TOTAL                            460.2G   474.9M   140.8M   541.8M       0K    11.0M       0K     6500
TOTAL, minus reserved VM space   393.5G   474.9M   140.8M   541.8M       0K    11.0M       0K     6500

                                          VIRTUAL   RESIDENT      DIRTY    SWAPPED ALLOCATION      BYTES DIRTY+SWAP          REGION
MALLOC ZONE                                  SIZE       SIZE       SIZE       SIZE      COUNT  ALLOCATED  FRAG SIZE  % FRAG   COUNT
===========                               =======  =========  =========  =========  =========  =========  =========  ======  ======
TOTAL                                        2.9G      42.5M      41.9M     464.6M     761131     212.5M     101.3M     21%    1197
"""


class Reading(unittest.TestCase):
    def test_vmmap_gives_peak_allocator_graphics_and_webassembly(self):
        got = memcheck.parse_vmmap(VMMAP)
        self.assertEqual(got["peak_mb"], 1228.8)
        self.assertEqual(got["malloc_live_mb"], 212.5)
        # dirty + swapped of the two (graphics) lines: (1 + 2) MB + (95 + 54) MB
        self.assertAlmostEqual(got["graphics_mb"], 152.0)
        self.assertAlmostEqual(got["wasm_mb"], 16.0)

    def test_an_output_without_those_lines_says_none(self):
        self.assertEqual(memcheck.parse_vmmap("nothing here"),
                         {"peak_mb": None, "malloc_live_mb": None, "graphics_mb": None, "wasm_mb": None})

    def test_footprint_sums_every_process(self):
        text = "a [1]: 64-bit    Footprint: 2048 KB\nb [2]: 64-bit    Footprint: 1.5 MB\n"
        self.assertEqual(memcheck.parse_footprint(text), 3.5)
        self.assertIsNone(memcheck.parse_footprint(""))

    def test_footprint_of_several_processes_counts_each_once(self):
        # Mutation: every "Footprint:" summed (review of #95) -> the Summary line doubles the total.
        text = ("argosd [11]: 64-bit    Footprint: 1552 KB (16384 bytes per page)\n"
                "    phys_footprint: 1552 KB\n"
                "argosd [12]: 64-bit    Footprint: 1552 KB (16384 bytes per page)\n"
                "    phys_footprint: 1552 KB\n"
                "Summary Footprint: 3073 KB\n")
        self.assertAlmostEqual(memcheck.parse_footprint(text), 3104 / 1024)

    def test_cpu_time(self):
        self.assertEqual(memcheck.cpu_seconds("1:02.50"), 62.5)
        self.assertEqual(memcheck.cpu_seconds("1-01:00:00"), 90000)

    def test_the_renderer_file_reads_as_the_shell_reads_it(self):
        with tempfile.TemporaryDirectory() as home:
            self.assertEqual(memcheck.renderer(home), "webgl")
            for text, said in [("dom\n", "dom"), (" dom ", "dom"), ("DOM", "webgl"), ("gpu", "webgl")]:
                with open(os.path.join(home, "renderer"), "w") as f:
                    f.write(text)
                self.assertEqual(memcheck.renderer(home), said, text)

    def test_the_page_counts_and_their_age_come_from_the_file(self):
        with tempfile.TemporaryDirectory() as home:
            self.assertEqual(memcheck.page_stats(home, now=1000), {})
            counts = {"dom_nodes": 5120, "live": 4, "screens": 32, "lines": 41000, "pieces": 18, "tabs": 3}
            with open(os.path.join(home, "page-stats.json"), "w") as f:
                json.dump({**counts, "at": 700}, f)
            # A window from before the band writes no pages: none open.
            self.assertEqual(memcheck.page_stats(home, now=1000), {**counts, "pages": 0, "page_age_s": 300})
            with open(os.path.join(home, "page-stats.json"), "w") as f:
                json.dump({**counts, "pages": 3, "at": 700}, f)
            self.assertEqual(memcheck.page_stats(home, now=1000)["pages"], 3)
            with open(os.path.join(home, "page-stats.json"), "w") as f:
                f.write("{not json")
            self.assertEqual(memcheck.page_stats(home, now=1000), {})

    def test_a_sessions_size_is_its_last_resize_or_the_start(self):
        start = {"kind": "raw", "key": "k", "cols": 120, "rows": 40, "events": [{"output": "YQ=="}]}
        self.assertEqual(memcheck.last_size(start), [120, 40])
        moved = {**start, "events": [{"resize": {"cols": 90, "rows": 30}}, {"output": "YQ=="},
                                     {"resize": {"cols": 100, "rows": 33}}]}
        self.assertEqual(memcheck.last_size(moved), [100, 33])

    def test_resized_counts_only_the_sessions_that_changed(self):
        before = {"sizes": {"a": [100, 30], "b": [100, 30], "c": [80, 24]}}
        after = {"sizes": {"a": [100, 30], "b": [120, 40], "d": [90, 20]}}
        self.assertEqual(memcheck.resized(before, after), 1)
        self.assertIsNone(memcheck.resized({}, after))


def window(peak, malloc, per_min=2000, hours=(0.5, 2.5, 4.9, 5.4), renderer="webgl"):
    born = "2026-11-21T10:00:00"
    rows = []
    for h in hours:
        minutes = int(h * 60)
        rows.append({"at": f"2026-11-21T{10 + minutes // 60:02d}:{minutes % 60:02d}:00", "window": 1, "content": 2,
                     "window_born": born, "footprint_mb": 500.0, "peak_mb": peak, "malloc_live_mb": malloc,
                     "messages_per_min": per_min, "renderer": renderer, "graphics_mb": 100.0})
    return rows


class Verdict(unittest.TestCase):
    def test_the_four_corners(self):
        for peak, malloc, said in [(900, 200, "fixed"), (900, 300, "partial"), (1100, 200, "partial"), (1500, 400, "not fixed")]:
            self.assertEqual(memcheck.judged(window(peak, malloc))[0], said)

    def test_the_round_nearest_5_h_is_judged(self):
        _, last, at = memcheck.judged(window(900, 200))
        self.assertAlmostEqual(at, 4.9, places=2)

    def test_a_quiet_window_stays_open(self):
        self.assertTrue(memcheck.judged(window(900, 200, per_min=1000))[0].startswith("open:"))

    def test_a_window_with_no_round_near_5_h_stays_open(self):
        self.assertTrue(memcheck.judged(window(900, 200, hours=(0.5, 2.5)))[0].startswith("open:"))

    def test_compare_puts_two_windows_side_by_side(self):
        table = memcheck.compare_rows([window(1500, 400), window(900, 200, renderer="dom")])
        self.assertEqual([t["verdict"] for t in table], ["not fixed", "fixed"])
        self.assertEqual([t["renderer"] for t in table], ["webgl", "dom"])
        self.assertEqual(table[0]["graphics_mb"], 100.0)


if __name__ == "__main__":
    unittest.main()
