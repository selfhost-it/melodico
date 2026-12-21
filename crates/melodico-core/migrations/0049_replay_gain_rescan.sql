-- Read ReplayGain tags once on the next scan, keeping each track at its existing id.
UPDATE tracks SET file_mtime = 0;
