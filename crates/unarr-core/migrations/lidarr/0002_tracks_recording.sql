-- The original's IX_Tracks_ForeignRecordingId (its migration 023):
-- identification looks releases up by the recordings AcoustID names.
CREATE INDEX tracks_recording ON tracks (foreign_recording_id);
