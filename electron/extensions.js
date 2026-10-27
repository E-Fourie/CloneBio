// File types CloneBio opens. One list, used by the open dialog, by launches from the
// operating system, and (checked by a test) by the installer's file associations.
module.exports = {
  PRIMARY: ['gb', 'gbk', 'gbff', 'genbank', 'gp', 'fa', 'fas', 'fasta', 'fna', 'faa', 'prot', 'protein', 'embl', 'ddbj', 'gff3', 'gff'],
  // Plain text is opened from the Open dialog but not registered with the system, which would take every .txt file.
  PLAIN: ['txt', 'seq'],
  // Gel photographs, opened in the Gel Image Editor. Not registered with the system either.
  IMAGE: ['tif', 'tiff', 'png', 'jpg', 'jpeg', 'bmp', 'webp'],
  // Read-only formats: opened and viewed, never written. A .dna file and a .protein file are other software's own formats, so Save asks
  // where to put a GenBank or GenPept copy instead of writing over them.
  READ_ONLY: ['dna', 'ab1'],
  get ALL() { return this.PRIMARY.concat(this.READ_ONLY); },
  get DIALOG() { return this.ALL.concat(this.PLAIN, this.IMAGE); }
};
