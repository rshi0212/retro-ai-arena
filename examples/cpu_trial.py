"""Optional local language-model trial. One CPU forward pass per controller decision."""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import re
import subprocess
import threading
import time

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

NAME = "SmolLM2-135M-Instruct-int8"
SHA = "0fab87142e3eb1fcacb881f8282e7473e62ad66920c347b81f088da6fda2da37"
MASKS = (0, 1, 2, 4, 8, 16, 32, 64, 128)
PROMPT = """You control a game. Reach the finish as fast as possible. Observe RAM changes and try controls.
Each row is [frame,previous action,nonzero RAM bytes as [address,value]].
Choose one digit for your next action: 0 wait, 1 A, 2 B, 3 select, 4 start, 5 up, 6 down, 7 left, 8 right.
Answer with a digit only."""


class Decoder:
    def __init__(self, root, name=NAME, sha=SHA):
        path = root / "model_quantized.onnx"
        if hashlib.sha256(path.read_bytes()).hexdigest() != sha:
            raise ValueError("unexpected model digest")
        digest = hashlib.sha256((root / "tokenizer.json").read_bytes()).hexdigest()
        if digest != "7d27c493c729a66ecefc837280b05d948b1ed50d130eebdbf911b1b36cf38ed7":
            raise ValueError("unexpected tokenizer digest")
        self.tokenizer = Tokenizer.from_file(str(root / "tokenizer.json"))
        self.digits = [self.tokenizer.token_to_id(str(n)) for n in range(len(MASKS))]
        if None in self.digits or len(set(self.digits)) != len(MASKS):
            raise ValueError("expected nine single-token actions")
        options = ort.SessionOptions()
        options.intra_op_num_threads = 2
        self.model = ort.InferenceSession(str(path), options, providers=["CPUExecutionProvider"])
        self.calls = []
        print("CPU decoder", name, sha, self.model.get_providers(), ort.__version__, flush=True)

    def forward(self, text):
        ids = self.tokenizer.encode(text, add_special_tokens=False).ids
        if len(ids) > 1024:
            raise ValueError("prompt too long for this trial")
        inputs = {
            "input_ids": np.array([ids], dtype=np.int64),
            "attention_mask": np.ones((1, len(ids)), dtype=np.int64),
            "position_ids": np.arange(len(ids), dtype=np.int64)[None, :],
        }
        feed = {}
        for item in self.model.get_inputs():
            if item.name.startswith("past_key_values."):
                feed[item.name] = np.empty((1, int(item.shape[1]), 0, int(item.shape[3])), dtype=np.float32)
            else:
                feed[item.name] = inputs[item.name]
        start = time.perf_counter_ns()
        output = self.model.run(["logits"], feed)[0][0, -1, self.digits]
        elapsed = (time.perf_counter_ns() - start) // 1000
        if not np.isfinite(output).all():
            raise ValueError("non-finite logits")
        return output, elapsed, len(ids)

    def choose(self, obs):
        n = len(self.calls)
        if obs["boundary"] != n or n >= 16:
            raise ValueError("out-of-order decision")
        rows = []
        for t, mask, values in obs["history"][-4:] + [[n, obs["previous_buttons"], obs["ram"]]]:
            rows.append([t, MASKS.index(mask), values])
        text = ("<|im_start|>system\n" + PROMPT + "<|im_end|>\n<|im_start|>user\n"
                + json.dumps(rows, separators=(",", ":")) + "<|im_end|>\n<|im_start|>assistant\n")
        output, elapsed, tokens = self.forward(text)
        action = MASKS[int(np.argmax(output))]
        self.calls.append({"frame": n + 1, "mask": action, "tokens": tokens, "us": elapsed,
                           "logits": [round(float(x), 5) for x in output]})
        return action


class Chat(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        size = int(self.headers.get("Content-Length", 0))
        if self.path != "/api/chat" or not 0 < size <= 65536 or "Authorization" in self.headers:
            return self.send_error(400)
        req = json.loads(self.rfile.read(size))
        if req["model"] != NAME:
            return self.send_error(400)
        obs = json.loads(req["messages"][1]["content"])
        mask = self.server.decoder.choose(obs)
        data = json.dumps({"done": True, "message": {"content": json.dumps({"buttons": mask})}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def run(args):
    if args.output.exists() or args.output.with_suffix(".json").exists():
        raise ValueError("choose unused output names")
    decoder = Decoder(args.weights)
    with HTTPServer(("127.0.0.1", 0), Chat) as server:
        server.decoder = decoder
        threading.Thread(target=server.serve_forever, daemon=True).start()
        command = [args.studio, args.host, "--local", NAME, "--ollama-port", str(server.server_port),
                   "--challenge", "37", "--baselines", "--export", args.output]
        if args.echo:
            command.append("--echo")
        try:
            subprocess.run(command, check=True, timeout=240, env={**os.environ, "OLLAMA_API_KEY": ""})
        finally:
            server.shutdown()
    data = json.loads(re.search(r'id="match">(.+?)</script>', args.output.read_text()).group(1))
    player = data["players"][0]
    actions = [c["mask"] for c in decoder.calls]
    if (len(actions) != 16 or player["status"] != "verified" or player["requests"] != 16
            or actions != [f["buttons"] for f in player["frames"]]):
        raise ValueError("model decisions did not match independently replayed inputs")
    record = {"model": NAME, "sha256": SHA, "profile": data["profile"], "challenge": 37,
              "finish": player["finish"], "calls": decoder.calls, "masks": MASKS}
    # Embed telemetry only after checking each input against the verified match.
    data["cpu"] = record
    payload = json.dumps(data, separators=(",", ":")).replace("<", chr(92) + "u003c")
    page = args.output.read_text()
    match = re.search(r'id="match">(.+?)</script>', page)
    args.output.write_text(page[:match.start(1)] + payload + page[match.end(1):])
    with args.output.with_suffix(".json").open("x") as report:
        json.dump(record, report, indent=2)
    print("CPU trial passed:", json.dumps(record, separators=(",", ":")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for arg in ("studio", "host", "weights", "output"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--echo", action="store_true")
    run(parser.parse_args())
