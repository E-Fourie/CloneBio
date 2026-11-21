// The privacy statement shown in Settings > About. It is a short form of PRIVACY.md, and test/privacy-text.test.js checks that every point
// below quotes a sentence that is still in that file, so the two cannot drift apart without a test failing. If PRIVACY.md changes, change
// `check` here to the new sentence and the wording next to it.
(function (root, factory) {
  const api = factory();
  if (typeof module === 'object' && module.exports) module.exports = api;
  else (root.CloneBioData = root.CloneBioData || {}).privacy = api;
})(typeof self !== 'undefined' ? self : this, function () {
  const title = 'Privacy';
  const summary = 'CloneBio has no accounts and sends no usage data, crash reports or analytics. Your files stay on your computer unless you send them somewhere yourself.';
  // text: what the window says. check: a sentence or phrase that must appear word for word in PRIVACY.md.
  const points = [
    { text: 'No accounts, usage data, crash reports or analytics are sent to the author. If CloneBio hits an unexpected error it writes a short report in its own folder on this computer (sequence letters and file paths removed); it is never sent anywhere, and Help > Crash Reports shows it.', check: 'CloneBio never sends it anywhere' },
    { text: 'Update check: about once a day CloneBio can ask GitHub whether a newer version exists. Only an ordinary web request is made; no file, sequence or name is sent. You can switch it off in Settings > General.', check: 'it can ask GitHub whether a newer version exists' },
    { text: 'Installing an update happens only when you press Update now or Download, and comes from CloneBio\'s release on GitHub.', check: 'it downloads the new version from CloneBio\'s GitHub release' },
    { text: 'Online sequence search: the sequence you choose goes to NCBI only after you press the search button and confirm. Do not send confidential sequences. NCBI handles them under its own terms.', check: 'sends the sequence you chose to NCBI' },
    { text: 'Settings, your spaces, recently opened files, open tabs and backup copies of files before they are first overwritten are kept in CloneBio\'s own folder on this computer. Deleting that folder removes them.', check: 'delete its application folder' }
  ];
  const full = 'The full statement is the file PRIVACY.md in CloneBio\'s GitHub project.';
  return { title, summary, points, full };
});
