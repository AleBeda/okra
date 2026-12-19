"""Export MolScribe (PLAN 12, step 2) to ONNX in three parts, then quantise them to 8 bits.

Usage (in third-party-models/venv: torch 1.13, molscribe, onnx 1.16, onnxruntime 1.19):
    HF_HUB_OFFLINE=1 venv/bin/python -I export.py CHECKPOINT.pth OUT_DIR [PART…]
(PART: encoder, decoder, edges, context, step; default all.)

Writes OUT_DIR/encoder.onnx (image 1x3x384x384, normalised as MolScribe's transform, to the
decoder's memory 1x144x256), decoder.onnx (tokens 1xT and memory to the next token's logits
and the hidden states 1xTx256: the whole prefix each step, no cache), edges.onnx (the atoms'
hidden states 1xKx256 to bond logits 1x7xKxK), their .int8.onnx versions (matrix products
only: onnxruntime has no CPU kernel for an 8-bit convolution) and vocab.json.

The decoder with a cache, as okra runs it: context.onnx (memory to each layer's keys and values
of the memory, 6x1x8x144x32 each: once per structure) and step.onnx (one token, its position,
the self-attention keys and values of the tokens before it, 6x1x8xTx32, and the memory's to
the next token's logits, the token's hidden state 1x1x256 and the keys and values with the
token's added, 6x1x8x(T+1)x32); step.int8.onnx.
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


class Context(nn.Module):
    def __init__(s, m):
        super().__init__()
        s.layers = m.decoder.decoder['chartok_coords'].decoder.transformer_layers

    def forward(s, memory):
        def shape(a, x):
            return x.view(1, -1, a.head_count, a.dim_per_head).transpose(1, 2)
        keys = [shape(l.context_attn, l.context_attn.linear_keys(memory)) for l in s.layers]
        values = [shape(l.context_attn, l.context_attn.linear_values(memory)) for l in s.layers]
        return torch.stack(keys), torch.stack(values)


class Step(nn.Module):
    def __init__(s, m):
        super().__init__()
        s.dec = m.decoder.decoder['chartok_coords']

    def forward(s, token, position, past_keys, past_values, memory_keys, memory_values):
        mods = list(s.dec.embeddings.make_embedding._modules.values())
        lut, pe = mods[0], mods[-1]
        x = lut(token.unsqueeze(-1)) * (pe.dim ** 0.5)
        x = x + pe.pe.index_select(0, position).transpose(0, 1)
        keys, values = [], []
        for i, layer in enumerate(s.dec.decoder.transformer_layers):
            cache = {'self_keys': past_keys[i], 'self_values': past_values[i],
                     'memory_keys': memory_keys[i], 'memory_values': memory_values[i]}
            # One token: no self-attention mask; the memory has no padding.
            x, _, _ = layer(x, x, None, None, layer_cache=cache, step=1)
            keys.append(cache['self_keys'])
            values.append(cache['self_values'])
        out = s.dec.decoder.layer_norm(x)
        return s.dec.output_layer(out[:, -1]), out, torch.stack(keys), torch.stack(values)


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
    parts = sys.argv[3:] or ['encoder', 'decoder', 'edges', 'context', 'step']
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
        if 'encoder' in parts:
            torch.onnx.export(enc, (x,), f'{out}/encoder.onnx', input_names=['image'],
                              output_names=['memory'], opset_version=14)
        toks = torch.tensor([[1, 5, 6, 7, 8, 9, 10]], dtype=torch.long)
        if 'decoder' in parts:
            torch.onnx.export(dec, (toks, mem), f'{out}/decoder.onnx',
                              input_names=['tokens', 'memory'], output_names=['logits', 'hidden'],
                              dynamic_axes={'tokens': {1: 'T'}, 'hidden': {1: 'T'}}, opset_version=14)
        if 'edges' in parts:
            torch.onnx.export(edg, (torch.zeros(1, 4, 256),), f'{out}/edges.onnx',
                              input_names=['hidden'], output_names=['edges'],
                              dynamic_axes={'hidden': {1: 'K'}, 'edges': {2: 'K', 3: 'K'}},
                              opset_version=14)
        ctx, step = Context(m).eval(), Step(m).eval()
        mk, mv = ctx(mem)
        if 'context' in parts:
            torch.onnx.export(ctx, (mem,), f'{out}/context.onnx', input_names=['memory'],
                              output_names=['memory_keys', 'memory_values'], opset_version=14)
        if 'step' in parts:
            past = torch.zeros(6, 1, 8, 3, 32)
            torch.onnx.export(step, (torch.tensor([[5]]), torch.tensor([3]), past, past, mk, mv),
                              f'{out}/step.onnx',
                              input_names=['token', 'position', 'past_keys', 'past_values',
                                           'memory_keys', 'memory_values'],
                              output_names=['logits', 'hidden', 'keys', 'values'],
                              dynamic_axes={'past_keys': {3: 'T'}, 'past_values': {3: 'T'},
                                            'keys': {3: 'T1'}, 'values': {3: 'T1'}},
                              opset_version=14)
    for n in [p for p in ['encoder', 'decoder', 'context', 'step'] if p in parts]:
        quantize_dynamic(f'{out}/{n}.onnx', f'{out}/{n}.int8.onnx', weight_type=QuantType.QInt8,
                         op_types_to_quantize=['MatMul', 'Gemm'])
    tok = m.tokenizer['chartok_coords']
    json.dump({'itos': {int(k): v for k, v in tok.itos.items()}, 'offset': tok.offset,
               'maxx': tok.maxx, 'maxy': tok.maxy}, open(f'{out}/vocab.json', 'w'))
    print(f'exported in {time.time() - t:.0f} s')


if __name__ == '__main__':
    main()
