"""Main processing script."""

from utils import clean_text, DataProcessor

def run_analysis(input_data):
    """Run the full analysis pipeline."""
    processor = DataProcessor(config={"debug": True})
    cleaned = processor.transform(input_data)
    return analyze_results(cleaned)

def analyze_results(data):
    """Analyze processed results."""
    return {"count": len(data), "items": data}

if __name__ == "__main__":
    result = run_analysis(["Hello", " World ", "Test"])
    print(result)
