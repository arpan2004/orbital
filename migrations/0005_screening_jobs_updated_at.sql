-- Add updated_at column to screening_jobs for progress tracking
ALTER TABLE screening_jobs
    ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT now();

-- Update existing rows
UPDATE screening_jobs SET updated_at = created_at WHERE updated_at IS NULL;

-- Create trigger to auto-update updated_at
CREATE OR REPLACE FUNCTION update_updated_at_column()
RETURNS TRIGGER AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ language 'plpgsql';

DROP TRIGGER IF EXISTS update_screening_jobs_updated_at ON screening_jobs;
CREATE TRIGGER update_screening_jobs_updated_at
    BEFORE UPDATE ON screening_jobs
    FOR EACH ROW
    EXECUTE FUNCTION update_updated_at_column();