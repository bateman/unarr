#!/usr/bin/env bash
# Milestone 6d: providers of classes the original no longer has, put in the
# copy before it starts, for golden-settings (scripts/lidarr-fixture.sh runs
# it with the data directory and the database's file name). The original
# removes them at its start (`ProviderFactory.RemoveMissingImplementations`);
# the replay inserts the same rows and starts the same way.
set -euo pipefail
python3 -I - "$1/$2" <<'PY'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("INSERT INTO Indexers (Name, Implementation, Settings, ConfigContract, EnableRss, EnableAutomaticSearch, EnableInteractiveSearch, Priority, Tags) VALUES ('Old Waffles', 'Waffles', '{}', 'WafflesSettings', 1, 1, 1, 25, '[]')")
c.execute("INSERT INTO Indexers (Name, Implementation, Settings, ConfigContract, EnableRss, EnableAutomaticSearch, EnableInteractiveSearch, Priority, Tags) VALUES ('Old Omgwtfnzbs', 'Omgwtfnzbs', '{}', 'OmgwtfnzbsSettings', 1, 1, 1, 25, '[]')")
c.execute("INSERT INTO Notifications (Name, OnGrab, Settings, Implementation, ConfigContract, OnUpgrade, Tags, OnRename, OnReleaseImport, OnHealthIssue, IncludeHealthWarnings, OnDownloadFailure, OnImportFailure, OnTrackRetag) VALUES ('Old NMA', 1, '{}', 'NotifyMyAndroid', 'NotifyMyAndroidSettings', 1, '[]', 0, 1, 0, 0, 0, 0, 0)")
c.execute("INSERT INTO Metadata (Enable, Name, Implementation, Settings, ConfigContract) VALUES (0, 'Old MediaBrowser', 'MediaBrowserMetadata', '{}', 'MediaBrowserMetadataSettings')")
c.commit()
c.close()
PY
