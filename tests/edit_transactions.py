"""Check rollback in one live SolidCraft session, including geometry and plugin data."""

from contextlib import contextmanager
import itertools
import json
from pathlib import Path
import subprocess
import sys


@contextmanager
def open_session(cli, package):
    with subprocess.Popen(
        [cli, "mcp", "--headless", "--structured", "--allow-path", str(package)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        text=True,
    ) as host:
        request_ids = itertools.count(1)

        def rpc(method, params):
            request_id = next(request_ids)
            request = dict(jsonrpc="2.0", id=request_id, method=method, params=params)
            host.stdin.write(json.dumps(request) + "\n")
            host.stdin.flush()
            while line := host.stdout.readline():
                response = json.loads(line)
                if response.get("id") == request_id:
                    assert "error" not in response, response
                    return response["result"]
            raise RuntimeError(f"SolidCraft exited during {method}")

        def call(command, *, error=None, **params):
            reply = rpc("tools/call", {
                "name": "call_command",
                "arguments": {"id": command, "params": params},
            })
            if error is not None:
                assert reply.get("isError") and error in str(reply), reply
                return None
            assert not reply.get("isError"), reply
            return reply["structuredContent"]["result"]

        rpc("initialize", {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": {"name": "so-pv-regressions", "version": "1"},
        })
        approval = call("plugin.inspect", path=str(package))["approval"]

        def run(entry, *, error=None, **params):
            reply = call("plugin.run", path=str(package),
                         approval=approval, entry=entry, params=params, error=error)
            return reply["result"] if reply is not None else None

        def snapshot():
            return (
                call("component.list", compact=True, bodies=True),
                call("storage.get", plugin="so-pv"),
                call("parameters.list"),
            )

        try:
            yield call, run, snapshot
        finally:
            host.stdin.close()
            assert host.wait(timeout=10) == 0


def check_transactions(cli, package):
    with open_session(cli, package) as (call, run, snapshot):

        shell = {"diameter_mm": 2000, "nominal_thickness_mm": 12, "length_mm": 3000}
        wizard = {"diameter_mm": 2000, "shell_length_mm": 3000,
                  "with_standard_nozzles": False, "with_bolt_holes": False}

        # medium_group is used in the final tech-spec step after five components are built.
        before = snapshot()
        assert before[1]["document"] is None
        run("pv-wizard-horizontal-tank", **wizard, medium_group="invalid", error="介质分组")
        assert snapshot() == before, "failed wizard changed an empty design"

        run("pv-wizard-horizontal-tank", **wizard)
        before = snapshot()
        doc = before[1]["document"]
        main = doc["assemblies"][0]["main_components"]
        left_head, old_shell, right_head = main
        run("insert-shell", **{**shell, "length_mm": 1}, edit_id=old_shell["id"], error="must be at least 100")
        assert snapshot() == before, "failed edit changed the existing design"
        run("insert-shell", **shell, edit_id=old_shell["id"], if_revision=0, error="期望 revision")
        assert snapshot() == before, "stale edit changed the existing design"

        edited_head = run("insert-head", diameter_mm=2000, nominal_thickness_mm=14,
                          direction="-X", edit_id=left_head["id"], if_revision=doc["data_revision"])
        actual = snapshot()
        current = actual[1]["document"]
        assert edited_head["id"] == left_head["id"] and edited_head["edited"]
        assert edited_head["data_revision"] == current["data_revision"]
        assert [c["id"] for c in current["assemblies"][0]["main_components"]] == [c["id"] for c in main]
        names = {c["name"] for c in actual[0]["components"]}
        assert left_head["component"] not in names and edited_head["component"] in names
        assert [w for w in doc["assemblies"][0]["welds"] if w["kind"] == "girth"] == [
            w for w in current["assemblies"][0]["welds"] if w["kind"] == "girth"
        ]

        def body_features(body):
            return call("model.body_features", body=body)["bodies"][0]["features"]

        # A second edit must retain the first edit's move of the downstream head.
        right_body = right_head["params"]["body"]
        run("insert-shell", **{**shell, "length_mm": 3100}, edit_id=old_shell["id"])
        previous_move = body_features(right_body)[-1]
        resized = run("insert-shell", **shell, edit_id=old_shell["id"])
        assert previous_move in body_features(right_body)

        nozzle = {"parent_id": old_shell["id"], "dn": 100, "angle_deg": 0,
                  "projection_mm": 220, "with_bolt_holes": False, "cut_opening": True}
        first = run("insert-nozzle", **nozzle, tag="N1", axial_pos_mm=800)
        first_cut = body_features(resized["body"])[-1]
        run("insert-nozzle", **nozzle, tag="N2", axial_pos_mm=1600)
        sibling_cut = body_features(resized["body"])[-1]
        edited = run("insert-nozzle", **nozzle, tag="N1", axial_pos_mm=900, edit_id=first["id"])
        assert edited["id"] == first["id"] and edited["opening"] == "cut"
        features = body_features(resized["body"])
        assert len(features) == 4 and sibling_cut in features and first_cut not in features, features
        # Editing a shell with cut openings must succeed and automatically re-apply both openings.
        rebuilt = run("insert-shell", **shell, edit_id=old_shell["id"])
        assert rebuilt["id"] == old_shell["id"] and rebuilt["edited"]
        assert len(rebuilt.get("reapplied_openings", [])) == 2, rebuilt
        rebuilt_features = body_features(rebuilt["body"])
        assert len(rebuilt_features) >= 4, rebuilt_features


def check_vertical_transactions(cli, package):
    with open_session(cli, package) as (_, run, snapshot):
        vw = run(
            "pv-wizard-horizontal-tank",
            vessel_preset="vertical_vessel",
            diameter_mm=1600,
            shell_length_mm=3000,
            with_standard_nozzles=False,
            with_bolt_holes=False,
        )
        assert vw["orientation"] == "vertical"
        v_doc = snapshot()[1]["document"]
        assert v_doc["assemblies"][0]["orientation"] == "vertical"
        v_shell = next(c for c in v_doc["assemblies"][0]["main_components"] if c["type"] == "shell")
        assert "start_z_mm" in v_shell["params"]
        v_noz = run(
            "insert-nozzle",
            parent_id=v_shell["id"],
            dn=100,
            tag="VN1",
            angle_deg=90,
            axial_pos_mm=1200,
            projection_mm=200,
            with_bolt_holes=False,
        )
        v_doc2 = snapshot()[1]["document"]
        v_noz_rec = next(t for t in v_doc2["assemblies"][0]["attachments"] if t["id"] == v_noz["id"])
        assert "abs_z_mm" in v_noz_rec["params"]
        assert v_noz_rec["params"].get("elevation_datum") == "vessel_base"
        sync_res = run("pv-sync")
        assert sync_res["ok"] is True


if __name__ == "__main__":
    cli_path = sys.argv[1]
    pkg_path = Path(sys.argv[2]).resolve()
    check_transactions(cli_path, pkg_path)
    check_vertical_transactions(cli_path, pkg_path)
    print("SolidCraft edit and wizard transaction regressions passed")
