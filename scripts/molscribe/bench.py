"""The exported models (float32 and 8-bit) on MolScribe's benchmark of real images (real.zip):
exact matches after RDKit canonicalisation, stereo ignored (the decoded SMILES carries none).

Usage: HF_HUB_OFFLINE=1 venv/bin/python -I bench.py CHECKPOINT.pth ONNX_DIR REAL_DIR
Samples 200 USPTO and 100 CLEF images (seed 7).
"""
import csv, random, sys, time
import cv2, numpy as np, onnxruntime as ort, torch
from rdkit import Chem, RDLogger
RDLogger.DisableLog('rdApp.*')
def canon(s):
    m = Chem.MolFromSmiles(s)
    return Chem.MolToSmiles(m, isomericSmiles=False) if m else None
def main():
    from molscribe import MolScribe
    ckpt, d, root = sys.argv[1], sys.argv[2], sys.argv[3]
    m = MolScribe(ckpt, device=torch.device('cpu'))
    tok = m.tokenizer['chartok_coords']
    sess = {s: (ort.InferenceSession(f'{d}/encoder{s}.onnx', providers=['CPUExecutionProvider']),
                ort.InferenceSession(f'{d}/decoder{s}.onnx', providers=['CPUExecutionProvider'])) for s in ['', '.int8']}
    masks = {}
    def read(s, x):
        enc, dec = sess[s]
        mem = enc.run(None, {'image': x})[0]
        seq = [1]
        for _ in range(480):
            lg = dec.run(['logits'], {'tokens': np.array([seq], dtype=np.int64), 'memory': mem})[0][0]
            if seq[-1] not in masks: masks[seq[-1]] = np.array(tok.get_output_mask(seq[-1]))
            n = int(np.where(masks[seq[-1]], -1e9, lg).argmax()); seq.append(n)
            if n == 2: break
        return tok.sequence_to_smiles(seq[1:])['smiles']
    for name, n in [('USPTO', 200), ('CLEF', 100)]:
        rows = list(csv.DictReader(open(f'{root}/{name}.csv')))
        random.Random(7).shuffle(rows)
        rows = rows[:n]
        ok = {'': 0, '.int8': 0}; agree = 0; valid = {'': 0, '.int8': 0}; t = {'': 0.0, '.int8': 0.0}
        for r in rows:
            img = cv2.cvtColor(cv2.imread(f'{root}/../{r["file_path"]}'), cv2.COLOR_BGR2RGB)
            x = m.transform(image=img, keypoints=[])['image'].unsqueeze(0).numpy()
            truth = canon(r['SMILES'])
            got = {}
            for s in ['', '.int8']:
                t0 = time.time(); got[s] = canon(read(s, x)); t[s] += time.time() - t0
                ok[s] += got[s] is not None and got[s] == truth
                valid[s] += got[s] is not None
            agree += got[''] == got['.int8']
        print(f'{name} n={n}: fp32 {ok[""]} right ({valid[""]} valid, {t[""]/n:.2f}s), int8 {ok[".int8"]} right ({valid[".int8"]} valid, {t[".int8"]/n:.2f}s), same reading {agree}', flush=True)
if __name__ == '__main__': main()
