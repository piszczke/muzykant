import unittest

from version import CARGO_VERSION, LOCK_VERSION, ROOT, bumped, is_feature, notes, parse


def commits(*messages):
    return [c for c in map(parse, messages) if c]


class Version(unittest.TestCase):
    def test_bumps_follow_the_table_in_agents_md(self):
        for version, messages, expected in [
            ("0.3.1", ["feat(app): x"], "0.4.0"),
            ("0.3.1", ["fix(core): x", "docs: y"], "0.3.2"),
            ("0.3.1", ["perf: x"], "0.3.2"),
            ("0.3.1", ["revert: x\n\nRefs: abc"], "0.3.2"),
            ("0.3.1", ["feat(store)!: x"], "0.4.0"),
            ("0.3.1", ["fix: x\n\nWhy.\n\nBREAKING-CHANGE: y"], "0.4.0"),
            ("1.2.3", ["feat: x"], "1.3.0"),
            ("1.2.3", ["fix!: x", "feat: y"], "2.0.0"),
            ("0.3.1", ["docs: x", "refactor: y", "ci: z"], None),
            ("0.3.1", [], None),
        ]:
            with self.subTest(messages=messages):
                self.assertEqual(bumped(version, commits(*messages)), expected)

    def test_only_something_new_is_released_without_asking(self):
        for messages, expected in [
            (["feat(app): x", "ci: y"], True),
            (["fix!: x"], True),
            (["fix: x", "perf: y", "docs: z"], False),
            ([], False),
        ]:
            with self.subTest(messages=messages):
                self.assertEqual(is_feature(commits(*messages)), expected)

    def test_every_crate_of_the_workspace_gets_the_number(self):
        crates = len(list((ROOT / "crates").glob("*/Cargo.toml")))
        self.assertEqual(len(LOCK_VERSION.findall((ROOT / "Cargo.lock").read_text())), crates)
        self.assertEqual(len(CARGO_VERSION.findall((ROOT / "Cargo.toml").read_text())), 1)

    def test_messages_outside_the_convention_do_not_count(self):
        self.assertEqual(commits("initial commit", "Merge pull request #1 from x"), [])

    def test_notes_name_breaking_changes_first(self):
        text = notes(commits("feat(app): add a", "feat(store)!: b\n\nBREAKING-CHANGE: old c", "ci: d"))
        self.assertTrue(text.startswith("## Zmiany niezgodne\n\n- **store:** old c\n"))
        self.assertIn("- **app:** add a", text)
        self.assertNotIn("- d", text)


if __name__ == "__main__":
    unittest.main()
