# Live studio scope review

Reviewed the clean Windows checkout, the existing brief and M1–M3 plan, all eight JSON presets, both DSP callers, the GUI callbacks, and the 19 passing baseline tests. No baseline GUI tests ran.

- Character presets mixed a weak filtered carrier with the dry voice. Validate the wet level, carrier pitch, and pairwise separation using the same modulator.
- Singing needs a melody-preserving signal path and Voiceover needs speech dynamics. Use the shared Vocoder for live and WAV, with explicit processing mode and compatible defaults for legacy presets.
- The GUI used default devices, assumed f32, read only channel one, and consumed unequal rates one-to-one. Use selected endpoint identities, device formats, bounded transfer and rate conversion. Test with Windows VB-CABLE and an independent capture client.
- Replace drag-only knobs with named keyboard controls, group voices by purpose, and keep routing visible at narrow and wide sizes. Preserve JSON save/load and original preset names. Hardware listening remains a performer acceptance check.

The controller request extends M4 to polyphonic USB MIDI and an accessible piano. Windows enumerated MPK mini 3. All factory sounds now require resynthesis, including tracked vocals. Verify held-note spectra, release and input isolation, pitch following, MIDI connection, and keyboard operation.

Final scope includes 18 independent character masks, five studio voices, on-device comparisons using private voice takes, MIDI knob pickup and pitch bend. OSC is explicit opt-in, restricted to a selected peer and tested on loopback. UI verification includes WCAG2ICT-based contrast, target sizes, reflow, named controls, native UIA rules and assistive invocation.

## M5 character review

At 7e5b863, Batman mixed in a sub-octave, Herald a fifth, and Elder and Ringmaster a detuned second oscillator. Cowboy added chorus and vibrato to a single glottal carrier. Detective also had imposed vibrato and drive. All six People presets used distortion. The owner's examples call for individual speakers whose identity survives a quiet, dry read.

Keep the factory IDs and the explicit performance controls. Verify the six default renders against a single glottal speaker with modulation and distortion disabled. Inspect the separate voice-design auditions using the same words, one isolated performance per file and a separate listening key. Human role recognition and live performance remain listening and latency gates.
