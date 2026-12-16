"""Invoke a CPU planner on the public Dock and Pulse programs. No remote inference."""
import argparse
import json
import os
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import threading

from cpu_trial import Decoder, NAME, SHA

PROMPT = """Select one pending state to explore to reach the finish quickly.
Each row is [index,buttons from start,stable RAM entries,changed pixel count].
Buttons 1 A, 2 B, 4 select, 8 start, 16 up, 32 down, 64 left, 128 right.
An automatic controller will test all buttons at that state. Choose one index digit."""


class PlanningChat(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        size = int(self.headers.get("Content-Length", "0"))
        if self.path != "/api/chat" or not 0 < size <= 65536 or "Authorization" in self.headers:
            return self.send_error(400)
        req = json.loads(self.rfile.read(size))
        name = req["model"]
        if name not in self.server.decoders or "images" in req["messages"][1]:
            return self.send_error(400)
        state = json.loads(req["messages"][1]["content"])
        menu = state["options"]
        if not 2 <= len(menu) <= 8 or not 1 <= state["turn"] <= 16:
            return self.send_error(400)
        rows = [[v["index"], v["route"], v["ram"], v["pixels"]] for v in menu]
        text = ("<|im_start|>system\n" + getattr(self.server, "prompt", PROMPT) + "<|im_end|>\n<|im_start|>user\n"
                + json.dumps(rows, separators=(",", ":")) + "<|im_end|>\n<|im_start|>assistant\n")
        if hasattr(self.server, "capture"):
            self.server.capture(state)
        scores, elapsed, tokens = self.server.decoders[name].forward(text)
        scores = scores[:len(menu)]
        choice = int(scores.argmax())
        self.server.calls[name].append({"turn": state["turn"], "choice": choice,
                                  "us": elapsed, "tokens": tokens,
                                  "logits": [float(v) for v in scores]})
        data = json.dumps({"done":True,"message":{"content":json.dumps({"choice":choice})}}).encode()
        self.send_response(200)
        self.send_header("Content-Type","application/json")
        self.send_header("Content-Length",str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def run(args):
    args.output.mkdir(parents=True, exist_ok=False)
    with HTTPServer(("127.0.0.1",0),PlanningChat) as server, TemporaryDirectory() as folder:
        server.decoders = {NAME: Decoder(args.weights)}
        threading.Thread(target=server.serve_forever,daemon=True).start()
        try:
            for game, reverse in [("dock",False),("pulse",False),("dock",True),("pulse",True)]:
                stem = game + ("-reverse" if reverse else "")
                server.calls = {NAME: []}
                cart = Path(folder) / (stem+".nes")
                subprocess.run([args.host,"--make-rom",game,"37",cart],check=True)
                page = args.output / (stem+".html")
                subprocess.run([args.studio,args.host,"--plan-rom",cart,
                    "--node",str(server.server_port),NAME,"--export",page]+(["--reverse"] if reverse else []),check=True,
                    timeout=280,stdout=subprocess.DEVNULL,text=True,env={**os.environ,"OLLAMA_API_KEY":""})
                html = page.read_text()
                match = re.search(r'id="plans">(.+?)</script>',html)
                report = json.loads(match[1])
                player = report["players"][0]
                assert player["name"] == NAME and player["status"] == "verified"
                events = [e for e in player["turns"] if len(e["menu"])>1]
                assert len(events)==player["requests"]==len(server.calls[NAME])>0
                for event,call in zip(events,server.calls[NAME]):
                    assert event["turn"]==call["turn"] and event["choice"]==call["choice"]
                    assert len(event["menu"])==len(call["logits"])
                report["cpu"]={"sha256":SHA,"calls":server.calls[NAME]}
                embedded = json.dumps(report,separators=(",",":")).replace("<",chr(92)+"u003c")
                page.write_text(html[:match.start(1)]+embedded+html[match.end(1):])
                page.with_suffix(".json").write_text(json.dumps(report["cpu"],indent=2))
                print("Planning CPU passed:",stem,[(p["name"],p["finish"],p["first_probe"],
                      p["states"],p["requests"]) for p in report["players"]],flush=True)
        finally:
            server.shutdown()


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    for arg in ("studio","host","weights","output"):
        parser.add_argument(arg,type=Path)
    run(parser.parse_args())
