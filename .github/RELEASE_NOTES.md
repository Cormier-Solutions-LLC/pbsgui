## PBSGui 0.4.0-cs.rc.47

- Choose the update repository from a dropdown. `sol1/pbsgui` is the Default for new installations. `Cormier-Solutions-LLC/pbsgui` is Experimental. Existing sources remain selected, and **Add a repo** accepts a custom GitHub repository.
- Choose an exact release before saving a repository or channel change. The compatibility review names affected relays, SQL connections, and jobs and offers **Cancel** and **Continue**.
- Use **Install on a server** or **Replace relay** to install the controller's relay build over an existing verified enrollment. PBSGui retains the enrollment and staging data. Incompatible relay paths stay disabled until a compatible agent authenticates again.
- Headers show a red circled exclamation for errors and available updates and a yellow one for warnings, including known excessive permissions on saved SQL logins.

Upgrade the controller to RC47 and open **Settings > Application updates > Update checks**. Apply the chosen version from **Available update**. Automatic controller and relay upgrades pause while the switch is pending. Releases without compatibility information, including older original desktop installers, require manual installation. Run the connection check and save in RC47 to record a SQL permission warning.

[Update source and version guide](https://github.com/Cormier-Solutions-LLC/pbsgui/wiki/Automatic-Updates)
