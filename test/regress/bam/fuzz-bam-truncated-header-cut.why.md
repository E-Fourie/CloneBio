Symptom: a BAM cut off inside its first block threw a raw RangeError
Root cause: header reads do not check the length of the data
Fix: not fixed yet (found by test/fuzz)
