Symptom: a BAM whose read size field was damaged made the reader loop or read past the end
Root cause: the block size was trusted without checking it against the data left
Fix: commit 4a14b39 (bug sweep)
