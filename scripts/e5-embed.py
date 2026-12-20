"""One-shot local CPU E5 embeddings; no network, server, or model downloads."""
import json
import sys
from pathlib import Path

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

REVISION = "614241f622f53c4eeff9890bdc4f31cfecc418b3"


def main():
    directory = Path(sys.argv[1])
    if (directory / "revision.txt").read_text(encoding="utf-8-sig").strip() != REVISION:
        raise ValueError("Unexpected model revision")
    request = json.loads(sys.stdin.buffer.read(256 * 1024))
    texts = request["texts"]
    if not isinstance(request["query"], bool) or not 1 <= len(texts) <= 32:
        raise ValueError("Invalid embedding request")
    if any(not isinstance(text, str) or len(text.encode()) > 4000 for text in texts):
        raise ValueError("Invalid input text")
    tokenizer = Tokenizer.from_file(str(directory / "tokenizer.json"))
    tokenizer.enable_truncation(max_length=512)
    tokenizer.enable_padding(pad_id=1, pad_token="<pad>")
    prefix = "query: " if request["query"] else "passage: "
    encodings = tokenizer.encode_batch([prefix + text for text in texts])
    ids = np.asarray([encoding.ids for encoding in encodings], dtype=np.int64)
    mask = np.asarray([encoding.attention_mask for encoding in encodings], dtype=np.int64)
    options = ort.SessionOptions()
    options.intra_op_num_threads = 2
    options.inter_op_num_threads = 1
    session = ort.InferenceSession(str(directory / "model.onnx"), sess_options=options, providers=["CPUExecutionProvider"])
    inputs = {"input_ids": ids, "attention_mask": mask, "token_type_ids": np.zeros_like(ids)}
    hidden = session.run(None, {item.name: inputs[item.name] for item in session.get_inputs()})[0]
    pooled = (hidden * mask[:, :, None]).sum(axis=1) / mask.sum(axis=1, keepdims=True)
    pooled /= np.linalg.norm(pooled, axis=1, keepdims=True)
    if pooled.shape != (len(texts), 384) or not np.isfinite(pooled).all():
        raise ValueError("Invalid embedding result")
    json.dump(pooled.astype(np.float32).tolist(), sys.stdout, allow_nan=False, separators=(",", ":"))


if __name__ == "__main__":
    main()
