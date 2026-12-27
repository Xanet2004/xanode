"""Opt-in loopback acceptance with installed Ollama models and a fresh Core.
Never execute generated code. Compare the returned expression with a fixed oracle.
"""
import json
import ast
import re
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time
import urllib.request
import urllib.error
import uuid
binary = Path(os.environ["XANODE_SERVER_BIN"]).resolve(strict=True)
with tempfile.TemporaryDirectory(prefix="xanode-082-") as directory:
    root = Path(directory)
    source = root / "synthetic-project"
    source.mkdir()
    (source / "sum.py").write_text("def add(left, right):\n    return left - right\n")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    # Synthetic loopback only. Refuse redirects, proxy configuration and inherited integration settings.
    class DirectOnly(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *args, **kwargs):
            return None
    local = urllib.request.build_opener(urllib.request.ProxyHandler({}), DirectOnly())
    url = f"http://127.0.0.1:{port}/v1/"
    config = root / "test.toml"
    config.write_text(f"""bind="127.0.0.1:{port}"
system_context=false
[discovery]
enabled=false
[[profiles]]
id="small"
label="Synthetic local"
kind="ollama"
endpoint="http://127.0.0.1:11434"
model="qwen3:4b-instruct"
context_tokens=8192
max_output_tokens=384
""")
    switch=os.environ.get("XANODE_ACCEPT_SWITCH")=="1"
    if switch:
        with config.open("a",encoding="utf-8") as f:
            f.write("""
[[profiles]]
id="secondary"
label="Synthetic secondary"
kind="ollama"
endpoint="http://127.0.0.1:11434"
model="qwen3.5:9b"
reasoning=false
context_tokens=8192
max_output_tokens=384
""")
    def start():
        process = subprocess.Popen([str(binary)], env=dict({k:v for k,v in os.environ.items() if not k.startswith('XANODE_')},XANODE_CONFIG=str(config),XANODE_DATA_DIR=str(root)),stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        for _ in range(120):
            try:
                if req("build")["version"] == "0.8.2":
                    return process
            except OSError:
                time.sleep(.15)
        process.terminate()
        raise RuntimeError("Core failed to start")
    def req(path, data=None):
        data = json.dumps(data).encode() if data is not None else None
        with local.open(urllib.request.Request(url+path,data=data,headers={"Content-Type":"application/json"}),timeout=10) as res:
            return json.loads(res.read() or "null")
    def settle(path):
        end=time.monotonic()+240
        while time.monotonic()<end:
            result=req(path)
            if result.get("status",result.get("state")) not in ("running","partial"):
                return result
            time.sleep(.25)
        raise TimeoutError("Synthetic provider timed out")
    core=start()
    try:
        cid=req("conversations",{"title":"Synthetic limited coding","profile_id":"small"})["id"]
        # The original identifier constraint appears only in the first source.
        history=[]
        for i in range(10):
            task=("You must preserve argument names left and right. " if i==0 else "")
            task+="Keep the function pure. Reply only OK. Synthetic Python notes: "+("Use integer inputs and return the arithmetic sum. "*43)+str(i)
            tid=str(uuid.uuid4())
            req("conversations/"+cid+"/turns",dict(client_message_id=tid,profile_id="small",text=task))
            original=settle("turns/"+tid)
            assert original["status"]=="committed",original.get("error")
            history.append(original)
        steps=[]
        for i,spec in enumerate(["Identify the operator error in this source: "+(source/"sum.py").read_text(),"Provide only the corrected Python return statement, keeping the originally required argument names.","Provide two executable assert statements for add including a negative number."]):
            steps.append({"id":f"s{i}","title":f"Part {i}","instruction":spec,"dependencies":[f"s{i-1}"] if i else []})
        draft={"title":"Synthetic addition","objective":"Correct the Python addition defect and supply tests. Use the original constraints. Write concise text only.","conversation_id":cid,"profile_id":"small","steps":steps}
        plan=req("agent/plans",draft)
        path="agent/plans/"+plan["id"]
        running=req(path+"/run",{"revision":plan["revision"]})
        for _ in range(100):
            latest=req(path)
            if latest["steps"][0]["turn_id"] and latest["state"]=="running":
                try:
                    req(path+"/pause",{"revision":latest["revision"]})
                except urllib.error.HTTPError as error:
                    if error.code==409:
                        continue
                    raise
                break
            time.sleep(.04)
        paused=settle(path)
        assert paused["state"]=="paused",[(s["state"],s.get("error")) for s in paused["steps"]]
        core.terminate()
        core.wait()
        time.sleep(.5)
        core=start()
        saved=req(path)
        assert saved["revision"]==paused["revision"] and saved["steps"]==paused["steps"]
        restore={"revision":saved["revision"]}
        if switch:
            restore["profile_id"]="secondary"
        req(path+"/resume",restore)
        final=settle(path)
        assert final["state"]=="completed",[(s["state"],s.get("error")) for s in final["steps"]]
        assert all(s["attempts"]==1 for s in final["steps"])
        assert final["profile_id"]==("secondary" if switch else "small")
        print("Restored profile:",final["profile_id"],flush=True)
        turns=[req("turns/"+s["turn_id"]) for s in final["steps"]]
        cumulative=sum((t.get("usage") or {}).get("prompt_tokens",0)+ (t.get("usage") or {}).get("output_tokens",0) for t in history+turns)
        events=sum(any(a["status"]=="compacted" for a in t["activities"]) for t in history+turns)
        print("Cumulative provider tokens",cumulative,"compacted turns",events,"checkpoint restored; attempts", [s["attempts"] for s in final["steps"]])
        assert cumulative>8192 and events>0 and "return left + right" in turns[1]["text"]
        print("Answer excerpt:",turns[1]["text"][:150],turns[2]["text"][:180],flush=True)
        # No eval, shell or file writes from generated output. Check only a bounded syntax subset.
        code=turns[2]["text"][:1500]
        checks=re.findall(r"assert\s+add\(\s*(-?\d{1,6}),\s*(-?\d{1,6})\s*\)\s*==\s*(-?\d{1,6})(?=[\s,]|$|`)",code)
        assert len(set(checks))>=2 and any(int(x)<0 or int(y)<0 for x,y,_ in checks) and all(int(x)+int(y)==int(total) for x,y,total in checks)
        returned=turns[1]["text"].strip().removeprefix("```python").removesuffix("```").strip()
        assert ast.dump(ast.parse(returned))==ast.dump(ast.parse("return left + right"))
        assert final["steps"][0]["turn_id"]==paused["steps"][0]["turn_id"]
        snapshot=req(path+"/checkpoint")
        assert snapshot["revision"]==final["revision"] and len(snapshot["references"])==3
        assert any(r["summary_revision"] and r["sources"] for r in snapshot["references"])
        assert all((t.get("usage") or {}).get("effective_context_tokens")==8192 for t in turns)
        print("Arithmetic oracle, original references and step continuity passed.")
        # Independent read-only fixture in the same disposable workspace. No grants, no network tools.
        cid=req("conversations",{"title":"Synthetic limited coding","profile_id":"small"})["id"]
        steps=[{"id":"search","title":"Query","instruction":"Invoke the memory_search function with query 'Synthetic project' in this turn. Verify any findings from its output.","required_tool":"memory_search"},{"id":"read","title":"Check first page","instruction":"Use the memory_list tool explicitly, limit 1, offset 0. Report only what the tool returns.","required_tool":"memory_list"}]
        plan=req("agent/plans",{"title":"Test tools","objective":"Call the required tool for the active step, even if a prior step seems to have answered it. Each step needs one real receipt.","conversation_id":cid,"profile_id":"small","steps":steps})
        path="agent/plans/"+plan["id"]
        req(path+"/run",{"revision":plan["revision"]})
        final=settle(path)
        print([(s["state"],s.get("error"),s.get("attempts"),bool(s.get("request_id"))) for s in final["steps"]])
        assert all(s.get("request_id") and s["state"]=="completed" for s in final["steps"])
    finally:
        core.terminate()
        core.wait()
        time.sleep(.35)
