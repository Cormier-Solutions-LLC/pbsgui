# Application editors and running jobs

Main tabs show saved records and summary cards. Add, Edit and Configure open
modal editors. Close or Escape returns to the previous control and clears typed
passwords and selected files. Long editors scroll within the dialog.

SQL setup uses Connection, Staging, Credentials and replicas, then Review and
save. A successful credential preview opens Review for the numbered scripts
and explicit grant confirmation. Existing connections can be saved without
creating an account. PBS setup uses Connection, Certificate, Destination, then
Test and save; manual entry skips the discovery stages. Back retains inputs.
The job editor remains a separate wizard view.

Settings cards use two columns on wider screens and one on smaller screens.
Certificates contains the outbound certificate policy. Apply Changes confirms
that the web service will restart and end browser sessions; engine jobs continue.

Administrators can cancel manual or scheduled jobs from the card or run view.
Cancellation remains pending until the engine reports completion. Cancelled
attempts are recorded as cancelled, rather than successful backups. Failed and
completed runs no longer retain a Running heading. Staged SQL files and journals
are preserved for reconciliation.
