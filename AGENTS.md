# PBSGui product boundary

PBSGui is an independent, self-hosted product. It is not part of the Cormier
application suite. Do not add Universal Access Management, LicensingServer,
Common.UI, Install Manager, shared application registration, licensing check-ins,
or centralized settings/theme clients.

Keep its interface assets, configuration and credentials owned by PBSGui.
Preserve PBSGui local accounts, optional Proxmox VE authentication, PBS/SQL
connections and operator-configured notification providers. Proxmox `/access`
API routes belong to Proxmox and must not be confused with the Access product.

GitHub upstream and fork release sources remain supported. Product separation
does not authorize deleting backup data, repositories, releases or other products.

This policy, suite-specific tests and cleanup documentation are fork-only. Do not
include them or commentary about suite integration in upstream commits, PR titles,
descriptions or comments. Keep upstream contributions focused on their own scope.
