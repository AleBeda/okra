"""Export MolScribe (PLAN 12, step 2) to ONNX in three parts, then quantise them to 8 bits.

Usage (in third-party-models/venv: torch 1.13, molscribe, onnx 1.16, onnxruntime 1.19):
    HF_HUB_OFFLINE=1 venv/bin/python -I export.py CHECKPOINT.pth OUT_DIR

Writes OUT_DIR/encoder.onnx (image 1x3x384x384, normalised as MolScribe's transform, to the
decoder's memory 1x144x256), decoder.onnx (tokens 1xT and memory to the next token's logits
and the hidden states 1xTx256: the whole prefix each step, no cache), edges.onnx (the atoms'
hidden states 1xKx256 to bond logits 1x7xKxK), their .int8.onnx versions (matrix products
only: onnxruntime has no CPU kernel for an 8-bit convolution) and vocab.json.
"""
import json, os, sys, time
import torch
import torch.nn as nn


class Enc(nn.Module):
    def __init__(s, m):
        super().__init__()
        s.enc, s.dec = m.encoder, m.decoder.decoder['chartok_coords']

    def forward(s, x):
        f, _ = s.enc(x)
        return s.dec.enc_transform(f)


class Dec(nn.Module):
    def __init__(s, m):
        super().__init__()
        s.dec = m.decoder.decoder['chartok_coords']

    def forward(s, tokens, memory):
        # As stepwise decoding does: position t gets pe[t]. (MolScribe's whole-sequence pass
        # indexes the encoding by batch, giving every position pe[0].)
        mods = list(s.dec.embeddings.make_embedding._modules.values())
        lut, pe = mods[0], mods[-1]
        emb = lut(tokens.unsqueeze(-1)) * (pe.dim ** 0.5)
        emb = emb + pe.pe[: tokens.size(1)].transpose(0, 1)
        pad = tokens.eq(0).unsqueeze(1)
        out, *_ = s.dec.decoder(tgt_emb=emb, memory_bank=memory, tgt_pad_mask=pad)
        return s.dec.output_layer(out[:, -1]), out


class Edges(nn.Module):
    def __init__(s, m):
        super().__init__()
        s.g = m.decoder.decoder['edges']

    def forward(s, hidden):
        b, l, dim = hidden.size()
        hh = torch.cat([hidden.unsqueeze(2).expand(b, l, l, dim),
                        hidden.unsqueeze(1).expand(b, l, l, dim)], dim=3)
        return s.g.mlp(hh).permute(0, 3, 1, 2)


def dec_mask(self, tgt_pad_mask, future):
    # The causal mask as a logical or (ONNX has no Add for booleans).
    n = tgt_pad_mask.size(-1)
    future_mask = torch.ones([n, n], dtype=torch.bool).triu(1).view(1, n, n)
    return torch.logical_or(tgt_pad_mask, future_mask)


def main():
    from molscribe import MolScribe
    from molscribe.transformer import decoder as d
    from onnxruntime.quantization import quantize_dynamic, QuantType
    d.TransformerDecoderLayerBase._compute_dec_mask = dec_mask
    ckpt, out = sys.argv[1], sys.argv[2]
    os.makedirs(out, exist_ok=True)
    m = MolScribe(ckpt, device=torch.device('cpu'))
    for mod in m.encoder.modules():
        if hasattr(mod, 'use_checkpoint'):
            mod.use_checkpoint = False
    t = time.time()
    with torch.no_grad():
        enc, dec, edg = Enc(m).eval(), Dec(m).eval(), Edges(m).eval()
        x = torch.zeros(1, 3, 384, 384)
        mem = enc(x)
        torch.onnx.export(enc, (x,), f'{out}/encoder.onnx', input_names=['image'],
                          output_names=['memory'], opset_version=14)
        toks = torch.tensor([[1, 5, 6, 7, 8, 9, 10]], dtype=torch.long)
        torch.onnx.export(dec, (toks, mem), f'{out}/decoder.onnx', input_names=['tokens', 'memory'],
                          output_names=['logits', 'hidden'],
                          dynamic_axes={'tokens': {1: 'T'}, 'hidden': {1: 'T'}}, opset_version=14)
        torch.onnx.export(edg, (torch.zeros(1, 4, 256),), f'{out}/edges.onnx', input_names=['hidden'],
                          output_names=['edges'],
                          dynamic_axes={'hidden': {1: 'K'}, 'edges': {2: 'K', 3: 'K'}}, opset_version=14)
    for n in ['encoder', 'decoder']:
        quantize_dynamic(f'{out}/{n}.onnx', f'{out}/{n}.int8.onnx', weight_type=QuantType.QInt8,
                         op_types_to_quantize=['MatMul', 'Gemm'])
    tok = m.tokenizer['chartok_coords']
    json.dump({'itos': {int(k): v for k, v in tok.itos.items()}, 'offset': tok.offset,
               'maxx': tok.maxx, 'maxy': tok.maxy}, open(f'{out}/vocab.json', 'w'))
    print(f'exported in {time.time() - t:.0f} s')


if __name__ == '__main__':
    main()
