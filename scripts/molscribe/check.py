"""Greedy decoding on the exported ONNX models against MolScribe's PyTorch decoding, crop by crop.

Usage: HF_HUB_OFFLINE=1 venv/bin/python -I check.py CHECKPOINT.pth ONNX_DIR CROPS_DIR [.int8]
Prints, per crop-*.png, the time of each part and whether the decoded SMILES is the same.
"""
import glob, sys, time
import cv2, numpy as np, onnxruntime as ort, torch


def main():
    from molscribe import MolScribe
    ckpt, d, crops = sys.argv[1], sys.argv[2], sorted(glob.glob(sys.argv[3] + '/crop-*.png'))
    suffix = sys.argv[4] if len(sys.argv) > 4 else ''
    m = MolScribe(ckpt, device=torch.device('cpu'))
    tok = m.tokenizer['chartok_coords']
    enc = ort.InferenceSession(f'{d}/encoder{suffix}.onnx', providers=['CPUExecutionProvider'])
    dec = ort.InferenceSession(f'{d}/decoder{suffix}.onnx', providers=['CPUExecutionProvider'])
    masks, same, te, td = {}, 0, 0.0, 0.0
    for c in crops:
        img = cv2.cvtColor(cv2.imread(c), cv2.COLOR_BGR2RGB)
        x = m.transform(image=img, keypoints=[])['image'].unsqueeze(0)
        with torch.no_grad():
            f, h = m.encoder(x)
            m.decoder.compute_confidence = False
            ref = m.decoder.decode(f, h)[0]['chartok_coords']['smiles']
        t0 = time.time()
        mem = enc.run(None, {'image': x.numpy()})[0]
        t1 = time.time()
        seq = [1]  # SOS
        for _ in range(480):
            logits = dec.run(['logits'], {'tokens': np.array([seq], dtype=np.int64), 'memory': mem})[0][0]
            # MolScribe's output constraint: after an atom an x, after an x a y coordinate.
            if seq[-1] not in masks:
                masks[seq[-1]] = np.array(tok.get_output_mask(seq[-1]))
            n = int(np.where(masks[seq[-1]], -1e9, logits).argmax())
            seq.append(n)
            if n == 2:  # EOS
                break
        t2 = time.time()
        te, td = te + t1 - t0, td + t2 - t1
        got = tok.sequence_to_smiles(seq[1:])['smiles']
        same += got == ref
        print(f'{c.split("/")[-1]} enc {t1 - t0:.2f}s dec {t2 - t1:.2f}s ({len(seq)} tokens) '
              f'{"same" if got == ref else "DIFF " + got + " vs " + ref}', flush=True)
    print(f'{same}/{len(crops)} same; mean encoder {te / len(crops):.2f}s, decoder {td / len(crops):.2f}s')


if __name__ == '__main__':
    main()
