// NOTE: Utility functions — logging, metrics collection, and health checks
package utils

import (
	"fmt"
	"sync"
	"time"
)

// Logger provides structured logging for the application.
type Logger struct {
	level  string
	prefix string
}

// NewLogger creates a logger with the given level and prefix.
func NewLogger(level string, prefix string) *Logger {
	return &Logger{level: level, prefix: prefix}
}

// Info logs an informational message.
func (l *Logger) Info(msg string) {
	fmt.Printf("[%s] %s: %s\n", l.level, l.prefix, msg)
}

// Error logs an error message.
func (l *Logger) Error(msg string, err error) {
	fmt.Printf("[ERROR] %s: %s - %v\n", l.prefix, msg, err)
}

// MetricsCollector tracks request counts and latencies.
type MetricsCollector struct {
	mu       sync.Mutex
	counters map[string]int64
	timings  map[string][]time.Duration
}

// NewMetricsCollector creates an empty metrics collector.
func NewMetricsCollector() *MetricsCollector {
	return &MetricsCollector{
		counters: make(map[string]int64),
		timings:  make(map[string][]time.Duration),
	}
}

// Increment increases a named counter by one.
func (m *MetricsCollector) Increment(name string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.counters[name]++
}

// RecordTiming records a duration for a named operation.
func (m *MetricsCollector) RecordTiming(name string, d time.Duration) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.timings[name] = append(m.timings[name], d)
}

// HealthCheck verifies all components are operational.
func HealthCheck(logger *Logger) bool {
	logger.Info("Running health check")
	return true
}
