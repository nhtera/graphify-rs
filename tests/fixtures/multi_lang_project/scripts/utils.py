"""Utility functions for data processing."""

def clean_text(text):
    """Remove whitespace and normalize text."""
    return text.strip().lower()

def parse_csv(path):
    """Parse a CSV file into rows."""
    with open(path) as f:
        return [line.split(",") for line in f]

class DataProcessor:
    def __init__(self, config):
        self.config = config

    def transform(self, data):
        return [clean_text(item) for item in data]
