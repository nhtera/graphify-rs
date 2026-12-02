package store

func Load(key string) string {
	return normalize(key)
}

func normalize(key string) string {
	return key
}
