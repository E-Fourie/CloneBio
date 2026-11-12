Symptom: a trace file cut off inside its header threw a raw RangeError
Root cause: reads at fixed offsets without checking the length of the file
Fix: not fixed yet (found by test/fuzz)
