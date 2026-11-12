Symptom: copying a feature on the minus strand with a join reversed its parts
Root cause: parts were kept in file order instead of reading order on the minus strand
Fix: commit 4a14b39 (bug sweep)
