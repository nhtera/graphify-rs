package com.example

import kotlin.collections.mutableListOf

interface Greetable {
    fun greet(): String
}

open class Person(val name: String) : Greetable {
    override fun greet(): String = "Hello, $name"
}

class Developer(name: String, val language: String) : Person(name) {
    override fun greet(): String = "Hello, I'm $name and I code in $language"

    fun code() {
        println("Coding in $language...")
    }
}

object AppConfig {
    val version = "1.0"
    fun getVersion(): String = version
}

fun main() {
    val dev = Developer("Alice", "Kotlin")
    println(dev.greet())
    dev.code()
    println(AppConfig.getVersion())
}
