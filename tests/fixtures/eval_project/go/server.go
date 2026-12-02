package store

func Serve(key string) string {
	return Load(key)
}
