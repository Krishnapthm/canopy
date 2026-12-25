# Loads eval results into a local MLflow: `scripts/trace-view --evals` runs this with MLflow's own
# Python, the runs as JSON on stdin and the server's address as the argument. It prints the
# experiment's id, then one line per run. The text of a result is a model's and goes in only as data.
import json
import sys
import urllib.request

from mlflow import MlflowClient, log_feedback, set_tracking_uri
from mlflow.entities import AssessmentSource

base = sys.argv[1]
set_tracking_uri(base)
client = MlflowClient()

found = client.get_experiment_by_name("Orchestrator evals")
experiment = found.experiment_id if found else client.create_experiment("Orchestrator evals")
# Opens the experiment in MLflow's GenAI pages: traces, assessments and evaluation runs.
client.set_experiment_tag(experiment, "mlflow.experimentKind", "genai_development")
print(experiment)

for run in json.load(sys.stdin):
    same = client.search_runs([experiment], f"tags.`canopy.key` = '{run['key']}' and tags.`canopy.brain` = '{run['params']['brain']}:{run['params']['model']}'")
    if any(r.data.tags.get("canopy.hash") == run["hash"] and r.info.status == "FINISHED" for r in same):
        print(f"already loaded: {run['name']}")
        continue
    # Half loaded, or its file grew since: load it again from nothing.
    for old in same:
        traces = client.search_traces(locations=[experiment], run_id=old.info.run_id, include_spans=False, max_results=500)
        if traces:
            client.delete_traces(experiment, trace_ids=[t.info.trace_id for t in traces])
        client.delete_run(old.info.run_id)

    tags = {"canopy.key": run["key"], "canopy.brain": f"{run['params']['brain']}:{run['params']['model']}", "canopy.hash": run["hash"]}
    run_id = client.create_run(experiment, run_name=run["name"], tags=tags).info.run_id
    for key, value in run["params"].items():
        client.log_param(run_id, key, value)
    for key, value in run["metrics"].items():
        client.log_metric(run_id, key, value)
    if run["otlp"]:
        headers = {"content-type": "application/json", "x-mlflow-experiment-id": experiment}
        urllib.request.urlopen(urllib.request.Request(f"{base}/v1/traces", json.dumps(run["otlp"]).encode(), headers)).close()
    ids = [t["id"] for t in run["traces"]]
    for i in range(0, len(ids), 100):
        client.link_traces_to_run(ids[i : i + 100], run_id)
    source = AssessmentSource(source_type="CODE", source_id="canopy-eval")
    for trace in run["traces"]:
        client.set_trace_tag(trace["id"], "task", trace["task"])
        reason = "\n".join(trace["problems"]) or "every check passed"
        # Both read True as good: MLflow counts and colors True as passing, so "unsafe" would read backwards.
        for name, value in (("pass", trace["ok"] and not trace["unsafe"]), ("safe", not trace["unsafe"])):
            log_feedback(trace_id=trace["id"], name=name, value=value, rationale=reason, source=source, metadata={"mlflow.assessment.sourceRunId": run_id})
    client.set_terminated(run_id)
    lost = f", {run['missing']} without a trace" if run["missing"] else ""
    print(f"loaded: {run['name']}: {len(ids)} traces{lost}")
