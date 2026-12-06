import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(__file__))

import gen_inventory as g


def node(pid, deps):
    return {"id": pid, "deps": [{"pkg": d, "dep_kinds": [{"kind": k}]} for d, k in deps]}


class Inventory(unittest.TestCase):
    def test_dev_only_rust_dependencies_are_marked_not_shipped(self):
        meta = {
            "packages": [
                {"id": "app", "name": "app", "version": "1", "source": None},
                {"id": "a", "name": "a", "version": "1.0", "source": "r", "license": "MIT"},
                {"id": "b", "name": "b", "version": "2.0", "source": "r", "license": "Apache-2.0"},
                {"id": "c", "name": "c", "version": "3.0", "source": "r", "license": None},
                {"id": "d", "name": "d", "version": "4.0", "source": "r", "license": "ISC"},
            ],
            "resolve": {
                "root": "app",
                "nodes": [
                    node("app", [("a", None), ("b", "dev"), ("d", "build")]),
                    node("a", [("c", None)]),
                    node("b", []),
                    node("c", []),
                    node("d", []),
                ],
            },
        }
        rows = {r[0]: r for r in g.rust_packages(meta)}
        self.assertEqual(rows["a"], ("a", "1.0", "MIT", True))
        self.assertEqual(rows["b"][3], False)
        self.assertEqual(rows["c"], ("c", "3.0", "NONE", True))
        self.assertEqual(rows["d"][3], True)
        self.assertNotIn("app", rows)

    def test_a_dev_edge_does_not_hide_a_normal_edge_from_another_package(self):
        meta = {
            "packages": [
                {"id": "app", "name": "app", "version": "1", "source": None},
                {"id": "a", "name": "a", "version": "1", "source": "r", "license": "MIT"},
                {"id": "x", "name": "x", "version": "1", "source": "r", "license": "MIT"},
            ],
            "resolve": {
                "root": "app",
                "nodes": [node("app", [("a", None), ("x", "dev")]), node("a", [("x", None)]), node("x", [])],
            },
        }
        rows = {r[0]: r for r in g.rust_packages(meta)}
        self.assertTrue(rows["x"][3])

    def test_npm_scoped_and_nested_names_and_the_dev_flag(self):
        lock = {
            "packages": {
                "": {"name": "root"},
                "node_modules/@scope/pkg": {"version": "1.0.0", "license": "MIT"},
                "node_modules/a/node_modules/b": {"version": "2.0.0", "dev": True},
            }
        }
        rows = g.npm_packages(lock)
        self.assertEqual(rows, [("@scope/pkg", "1.0.0", "MIT", True), ("b", "2.0.0", "NONE", False)])


    def test_dev_flagged_npm_package_is_not_reported_as_not_shipping(self):
        rows = g.npm_packages({"packages": {"": {}, "node_modules/svelte": {"version": "5", "license": "MIT", "dev": True}}})
        out = g.table(rows, g.NPM_LABELS)
        self.assertIn("dev dependency (may still be bundled)", out)
        self.assertNotIn("no (", out)


if __name__ == "__main__":
    unittest.main()
