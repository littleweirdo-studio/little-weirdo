#!/usr/bin/env python3
"""Converts GM presets of a SoundFont 2 file into Little Weirdo sample patches.

Each preset becomes one patch using the sample nearest middle C (patches have no
key zones). Samples are resampled to the output rate (44.1 kHz) as 16-bit mono
little-endian PCM and appended to the commando sample set; loop points, root key
and the volume envelope are carried over.

usage: sf2_to_patches.py [first_sample_id]
"""
import array
import json
import math
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOUNDBANK = HERE.parent / "soundbank" / "synth"
TEMPLATE = SOUNDBANK / "patches" / "sampler_piano.json"
SF2 = HERE / "TimGM6mb.sf2"
RATE = 44_100
MAX_ONE_SHOT_SECONDS = 2.0

PRESETS = [  # (GM program, patch name)
    (0, "sf_grand_piano"),
    (4, "sf_electric_piano"),
    (11, "sf_vibraphone"),
    (24, "sf_nylon_guitar"),
    (32, "sf_acoustic_bass"),
    (48, "sf_strings"),
    (56, "sf_trumpet"),
    (73, "sf_flute"),
]

GEN_ATTACK, GEN_HOLD, GEN_DECAY, GEN_SUSTAIN, GEN_RELEASE = 34, 35, 36, 37, 38
GEN_KEYRANGE, GEN_INSTRUMENT, GEN_SAMPLEID = 43, 41, 53
GEN_SAMPLEMODES, GEN_ROOTKEY = 54, 58


def chunks(data, offset, end):
    while offset + 8 <= end:
        tag, size = struct.unpack_from("<4sI", data, offset)
        yield tag, offset + 8, size
        offset += 8 + size + (size & 1)


def parse(path):
    data = path.read_bytes()
    lists = {}
    for tag, start, size in chunks(data, 12, len(data)):
        if tag == b"LIST":
            kind = data[start : start + 4]
            for sub, s, n in chunks(data, start + 4, start + size):
                lists[(kind, sub)] = data[s : s + n]
    return lists


def records(blob, fmt):
    step = struct.calcsize(fmt)
    return [struct.unpack_from(fmt, blob, i) for i in range(0, len(blob) - step + 1, step)]


def zones(bags, gens, first, last):
    result = []
    for bag in range(first, last):
        start, end = bags[bag][0], bags[bag + 1][0]
        result.append({g[0]: g[1] for g in gens[start:end]})
    return result


def key_range(zone):
    if GEN_KEYRANGE in zone:
        return zone[GEN_KEYRANGE] & 0xFF, zone[GEN_KEYRANGE] >> 8
    return 0, 127


def seconds(zone, gen, default):
    return 2 ** (zone.get(gen, default) / 1200)


def main():
    first_id = int(sys.argv[1]) if len(sys.argv) > 1 else 16
    lists = parse(SF2)
    smpl = array.array("h")
    smpl.frombytes(lists[(b"sdta", b"smpl")])
    phdr = records(lists[(b"pdta", b"phdr")], "<20sHHHIII")
    pbag = records(lists[(b"pdta", b"pbag")], "<HH")
    pgen = records(lists[(b"pdta", b"pgen")], "<Hh")
    inst = records(lists[(b"pdta", b"inst")], "<20sH")
    ibag = records(lists[(b"pdta", b"ibag")], "<HH")
    igen = records(lists[(b"pdta", b"igen")], "<Hh")
    shdr = records(lists[(b"pdta", b"shdr")], "<20sIIIIIBbHH")

    template = json.loads(TEMPLATE.read_text())
    samples_dir = SOUNDBANK / "samples"
    patches_dir = SOUNDBANK / "patches"
    next_id = first_id

    for program, name in PRESETS:
        index = next(
            i for i, p in enumerate(phdr[:-1]) if p[1] == program and p[2] == 0
        )
        pzones = zones(pbag, pgen, phdr[index][3], phdr[index + 1][3])
        instrument = next(z[GEN_INSTRUMENT] for z in pzones if GEN_INSTRUMENT in z)
        izones = zones(ibag, igen, inst[instrument][1], inst[instrument + 1][1])
        candidates = [
            z for z in izones if GEN_SAMPLEID in z and key_range(z)[0] <= 60 <= key_range(z)[1]
        ] or [z for z in izones if GEN_SAMPLEID in z]
        zone = candidates[0]
        global_zone = izones[0] if GEN_SAMPLEID not in izones[0] else {}
        merged = {**global_zone, **zone}

        (_, start, end, loop_start, loop_end, rate, pitch, _, _, kind) = shdr[
            merged[GEN_SAMPLEID]
        ]
        if kind != 1:
            print(f"{name}: stereo/linked sample, using its mono data")
        looping = merged.get(GEN_SAMPLEMODES, 0) & 1 == 1 and loop_end > loop_start
        root = merged.get(GEN_ROOTKEY, -1)
        root = pitch if root < 0 else root

        ratio = RATE / rate
        source = smpl[start:end]
        if looping:
            length = int((end - start) * ratio)
        else:
            length = min(int((end - start) * ratio), int(MAX_ONE_SHOT_SECONDS * RATE))
        out = array.array("h")
        for i in range(length):
            position = i / ratio
            base = int(position)
            frac = position - base
            a = source[min(base, len(source) - 1)]
            b = source[min(base + 1, len(source) - 1)]
            out.append(int(a + (b - a) * frac))
        if not looping:
            fade = min(len(out), 512)
            for i in range(fade):
                out[len(out) - 1 - i] = out[len(out) - 1 - i] * i // fade
        if sys.byteorder == "big":
            out.byteswap()
        (samples_dir / f"{next_id:03}_sample.raw").write_bytes(out.tobytes())

        if looping:
            ls = int((loop_start - start) * ratio)
            le = min(int((loop_end - start) * ratio), length)
        else:
            ls = le = 0

        sustain_cb = max(0, merged.get(GEN_SUSTAIN, 0))
        envelope = {
            "attack_time": min(int(seconds(merged, GEN_ATTACK, -12000) * 1000), 5000),
            "decay_time": min(int(seconds(merged, GEN_DECAY, -12000) * 1000), 5000),
            "release_time": min(max(int(seconds(merged, GEN_RELEASE, -12000) * 1000), 50), 3000),
            "sustain_level": max(1, min(100, round(100 * 10 ** (-sustain_cb / 200)))),
        }
        if not looping:
            envelope["sustain_level"] = max(envelope["sustain_level"], 80)

        patch = json.loads(json.dumps(template))
        patch["name"] = name
        patch["envelops"] = [dict(envelope) for _ in patch["envelops"]]
        patch["source"] = {
            "Samples": {
                "sample_id": next_id,
                "is_drums": False,
                "loop_start": ls,
                "loop_end": le,
                "one_shot": not looping,
                "base_key": root,
            }
        }
        (patches_dir / f"{name}.json").write_text(json.dumps(patch, indent=2) + "\n")
        print(f"{name}: sample {next_id} root {root} frames {len(out)} loop {ls}..{le} env {envelope}")
        next_id += 1


if __name__ == "__main__":
    main()
